// SPDX-License-Identifier: MPL-2.0

use crate::assessment::{self, BudgetStatus};
use crate::benchmark::{self, Request, ResultReport};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MEMORY_OVERHEAD_MIB: u64 = 512;
const MEMORY_RESERVE_MIB: u64 = 1024;
const DISK_RESERVE_BYTES: u64 = crate::resource_headroom::MINIMUM_DISK_HEADROOM_BYTES;
const CAPTURE_LIMIT_BYTES: usize = benchmark::MAX_RUNTIME_OUTPUT_BYTES;
const POLL_INTERVAL: Duration = Duration::from_millis(25);
const RESOURCE_SAMPLE_INTERVAL: Duration = Duration::from_millis(250);
const PIPE_DRAIN_TIMEOUT: Duration = Duration::from_secs(1);
const PROCESS_TERMINATION_TIMEOUT: Duration = Duration::from_secs(1);

static CANCEL_REQUESTED: AtomicBool = AtomicBool::new(false);
static CTRL_C_HANDLER: OnceLock<bool> = OnceLock::new();

#[derive(Debug)]
struct ProcessOutput {
    stdout: Vec<u8>,
    elapsed: Duration,
    peak_working_set_bytes: Option<u64>,
    working_set_source: &'static str,
}

#[derive(Debug)]
struct Preflight {
    runtime_path: PathBuf,
    model_bytes: u64,
    model_header: crate::model::ModelHeader,
    required_bytes: u64,
    available_bytes: u64,
    available_commit_bytes: u64,
    available_disk_bytes: u64,
}

pub fn run(
    request: &Request,
    available_memory: Option<u64>,
    available_commit: Option<u64>,
) -> Result<ResultReport, &'static str> {
    initialize_cancellation(&CANCEL_REQUESTED, register_ctrl_c_handler)?;

    let mut preflight = validate_and_preflight(request, available_memory, available_commit)?;
    let command = benchmark_command(request, &preflight.runtime_path);
    // Recheck after path inspection and command construction, before any child starts.
    let fresh = crate::hardware::platform_memory()
        .ok_or("fresh physical memory measurement unavailable; benchmark was not started")?;
    if fresh.available_bytes < preflight.required_bytes {
        return Err("fresh available physical memory is insufficient; benchmark was not started");
    }
    let fresh_disk = crate::resource_headroom::minimum_available_for_paths(
        filesystem_query_path_for_selected_file(&request.model),
        filesystem_query_path_for_selected_file(&preflight.runtime_path),
    );
    validate_commit_and_disk_headroom(
        preflight.required_bytes,
        fresh.available_commit_bytes,
        fresh_disk,
    )?;
    preflight.available_bytes = fresh.available_bytes;
    preflight.available_commit_bytes = fresh
        .available_commit_bytes
        .ok_or("fresh commit headroom unavailable")?;
    preflight.available_disk_bytes = fresh_disk.ok_or("fresh disk headroom unavailable")?;
    complete_run(
        request,
        preflight,
        command,
        &CANCEL_REQUESTED,
        runtime_memory_guard,
    )
}

fn complete_run(
    request: &Request,
    preflight: Preflight,
    command: Command,
    cancel_requested: &AtomicBool,
    resource_guard: impl FnMut() -> Result<(), &'static str>,
) -> Result<ResultReport, &'static str> {
    verify_model_before_launch(
        &request.model,
        preflight.model_bytes,
        &preflight.model_header,
    )?;
    let output = execute_command_monitored(
        command,
        Duration::from_secs(request.timeout_seconds),
        cancel_requested,
        resource_guard,
    )?;
    let metrics = benchmark::parse_llama_bench_json(&output.stdout, request)?;

    Ok(ResultReport {
        model_bytes: preflight.model_bytes,
        prompt_tokens: request.prompt_tokens,
        generation_tokens: request.generation_tokens,
        repetitions: request.repetitions,
        threads: request.threads,
        requested_gpu_layers: request.gpu_layers,
        timeout_seconds: request.timeout_seconds,
        preflight_required_bytes: preflight.required_bytes,
        preflight_available_bytes: preflight.available_bytes,
        preflight_commit_available_bytes: preflight.available_commit_bytes,
        preflight_disk_required_bytes: DISK_RESERVE_BYTES,
        preflight_disk_available_bytes: preflight.available_disk_bytes,
        runtime_build_commit: metrics.build_commit,
        runtime_build_number: metrics.build_number,
        prompt: metrics.prompt,
        generation: metrics.generation,
        process_elapsed_millis: u64::try_from(output.elapsed.as_millis()).unwrap_or(u64::MAX),
        process_peak_working_set_bytes: output.peak_working_set_bytes,
        working_set_source: output.working_set_source,
    })
}

fn verify_model_before_launch(
    path: &Path,
    expected_bytes: u64,
    expected_header: &crate::model::ModelHeader,
) -> Result<(), &'static str> {
    let (header, metadata) = crate::model::inspect_file_snapshot(path)
        .map_err(|_| "selected model changed before runtime launch")?;
    if metadata.len() != expected_bytes || &header != expected_header {
        return Err("selected model changed before runtime launch");
    }
    Ok(())
}

fn runtime_memory_guard() -> Result<(), &'static str> {
    let reserve = MEMORY_RESERVE_MIB * 1_048_576;
    let memory = crate::hardware::platform_memory()
        .ok_or("benchmark runtime memory observation is unavailable")?;
    if memory.available_bytes < reserve
        || memory
            .available_commit_bytes
            .map_or(true, |available| available < reserve)
    {
        return Err("benchmark crossed the observed physical or commit memory reserve");
    }
    Ok(())
}

fn validate_and_preflight(
    request: &Request,
    available_memory: Option<u64>,
    available_commit: Option<u64>,
) -> Result<Preflight, &'static str> {
    let runtime_path = resolve_runtime_path(&request.runtime)?;

    let model_metadata = std::fs::symlink_metadata(&request.model)
        .map_err(|_| "selected model file cannot be inspected")?;
    if !model_metadata.file_type().is_file() || model_metadata.len() == 0 {
        return Err("selected model must be a nonempty regular local file");
    }
    let (model_header, confirmed_model_metadata) =
        crate::model::inspect_file_snapshot(&request.model)?;
    if confirmed_model_metadata.len() != model_metadata.len() {
        return Err("selected model file changed during inspection");
    }

    let estimate = assessment::evaluate(
        confirmed_model_metadata.len(),
        MEMORY_OVERHEAD_MIB,
        MEMORY_RESERVE_MIB,
        available_memory,
    )?;
    match estimate.status {
        BudgetStatus::WithinEstimatedBudget => {
            let available_bytes = estimate
                .available_bytes
                .ok_or("available physical memory is unavailable")?;
            let available_commit_bytes = available_commit
                .ok_or("available OS commit headroom is unavailable; benchmark was not started")?;
            let model_filesystem_path = filesystem_query_path_for_selected_file(&request.model);
            let runtime_filesystem_path = filesystem_query_path_for_selected_file(&runtime_path);
            let available_disk_bytes =
                crate::resource_headroom::minimum_available_for_paths(
                    model_filesystem_path,
                    runtime_filesystem_path,
                )
                .ok_or("available disk headroom is unavailable; benchmark was not started")?;
            validate_commit_and_disk_headroom(
                estimate.required_bytes,
                available_commit,
                Some(available_disk_bytes),
            )?;
            Ok(Preflight {
                runtime_path,
                model_bytes: estimate.model_bytes,
                model_header,
                required_bytes: estimate.required_bytes,
                available_bytes,
                available_commit_bytes,
                available_disk_bytes,
            })
        }
        BudgetStatus::ExceedsEstimatedBudget => {
            Err("estimated memory requirement exceeds available physical memory; benchmark was not started")
        }
        BudgetStatus::Unverified => {
            Err("available physical memory is unavailable; benchmark was not started")
        }
    }
}

fn filesystem_query_path_for_selected_file(path: &Path) -> &Path {
    #[cfg(target_os = "linux")]
    {
        // Linux statvfs accepts a file path and resolves the filesystem of a per-file mount.
        path
    }
    #[cfg(not(target_os = "linux"))]
    {
        // GetDiskFreeSpaceExW requires a directory; retain parent-directory handling there.
        path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
    }
}

fn validate_commit_and_disk_headroom(
    required_memory_bytes: u64,
    available_commit_bytes: Option<u64>,
    available_disk_bytes: Option<u64>,
) -> Result<(), &'static str> {
    let available_commit_bytes = available_commit_bytes
        .ok_or("available OS commit headroom is unavailable; benchmark was not started")?;
    if available_commit_bytes < required_memory_bytes {
        return Err("estimated memory requirement exceeds available OS commit headroom; benchmark was not started");
    }

    let available_disk_bytes = available_disk_bytes
        .ok_or("available disk headroom is unavailable; benchmark was not started")?;
    if available_disk_bytes < DISK_RESERVE_BYTES {
        return Err("less than 1 GiB of disk headroom remains on a selected filesystem; benchmark was not started");
    }

    Ok(())
}

fn resolve_runtime_path(selected: &Path) -> Result<PathBuf, &'static str> {
    #[cfg(windows)]
    if !selected
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        return Err("selected runtime must be a Windows executable file");
    }

    let selected_metadata =
        std::fs::symlink_metadata(selected).map_err(|_| "selected runtime cannot be inspected")?;
    if !selected_metadata.file_type().is_file() {
        return Err("selected runtime must be a regular local file");
    }

    let resolved =
        std::fs::canonicalize(selected).map_err(|_| "selected runtime cannot be inspected")?;
    let resolved_metadata =
        std::fs::symlink_metadata(&resolved).map_err(|_| "selected runtime cannot be inspected")?;
    if !resolved_metadata.file_type().is_file() {
        return Err("selected runtime must be a regular local file");
    }
    Ok(resolved)
}

fn benchmark_arguments(request: &Request) -> Vec<std::ffi::OsString> {
    [
        "-m".into(),
        request.model.as_os_str().to_owned(),
        "-p".into(),
        request.prompt_tokens.to_string().into(),
        "-n".into(),
        request.generation_tokens.to_string().into(),
        "-r".into(),
        request.repetitions.to_string().into(),
        "-t".into(),
        request.threads.to_string().into(),
        "-ngl".into(),
        request.gpu_layers.to_string().into(),
        "-o".into(),
        "json".into(),
        "--no-warmup".into(),
    ]
    .into()
}

fn isolate_runtime_environment(command: &mut Command) {
    // Preserve only basic, non-credential OS lookup and temporary-path settings.
    // This is not a filesystem/network sandbox, nor proof that a trusted runtime
    // cannot read credentials elsewhere. No arbitrary inherited environment.
    command.env_clear();
    for name in [
        "PATH",
        "SystemRoot",
        "WINDIR",
        "SystemDrive",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "TEMP",
        "TMP",
        "TMPDIR",
        "CUDA_VISIBLE_DEVICES",
        "HIP_VISIBLE_DEVICES",
        "ROCR_VISIBLE_DEVICES",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
}

fn benchmark_command(request: &Request, runtime_path: &Path) -> Command {
    let mut command = Command::new(runtime_path);
    command.args(benchmark_arguments(request));
    isolate_runtime_environment(&mut command);
    command
}

fn register_ctrl_c_handler() -> Result<(), &'static str> {
    let registered = *CTRL_C_HANDLER.get_or_init(|| {
        ctrlc::set_handler(|| CANCEL_REQUESTED.store(true, Ordering::SeqCst)).is_ok()
    });
    if registered {
        Ok(())
    } else {
        Err("cannot register benchmark cancellation handler")
    }
}

fn initialize_cancellation(
    cancel_requested: &AtomicBool,
    register_handler: impl FnOnce() -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    cancel_requested.store(false, Ordering::SeqCst);
    register_handler()
}

#[cfg(test)]
fn execute_command(
    command: Command,
    timeout: Duration,
    cancel_requested: &AtomicBool,
) -> Result<ProcessOutput, &'static str> {
    execute_command_monitored(command, timeout, cancel_requested, || Ok(()))
}

fn execute_command_monitored(
    mut command: Command,
    timeout: Duration,
    cancel_requested: &AtomicBool,
    mut resource_guard: impl FnMut() -> Result<(), &'static str>,
) -> Result<ProcessOutput, &'static str> {
    if cancel_requested.load(Ordering::SeqCst) {
        return Err("benchmark was canceled before it started");
    }
    resource_guard()?;
    let started = Instant::now();
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, process_group) = spawn_owned(&mut command)?;
    let output = child
        .stdout
        .take()
        .ok_or("benchmark output pipe could not be created");
    let errors = child
        .stderr
        .take()
        .ok_or("benchmark error pipe could not be created");
    let (output, errors) = match (output, errors) {
        (Ok(output), Ok(errors)) => (output, errors),
        _ => {
            return Err(terminate_owned(&mut child, &process_group)
                .err()
                .unwrap_or("benchmark output pipes could not be created"));
        }
    };

    let too_large = Arc::new(AtomicBool::new(false));
    let output_reader = match start_pipe_reader(output, true, Arc::clone(&too_large)) {
        Ok(reader) => reader,
        Err(_) => {
            return Err(terminate_owned(&mut child, &process_group)
                .err()
                .unwrap_or("benchmark output reader could not be started"));
        }
    };
    let error_reader = match start_pipe_reader(errors, false, Arc::clone(&too_large)) {
        Ok(reader) => reader,
        Err(_) => {
            let cleanup = terminate_owned(&mut child, &process_group);
            discard_pipe_reader(output_reader, Instant::now() + PIPE_DRAIN_TIMEOUT);
            return Err(cleanup
                .err()
                .unwrap_or("benchmark output reader could not be started"));
        }
    };

    let mut peak_working_set_bytes = None;
    let mut next_resource_sample = Instant::now() + RESOURCE_SAMPLE_INTERVAL;
    let status = loop {
        if Instant::now() >= next_resource_sample {
            if let Err(reason) = resource_guard() {
                let cleanup = terminate_owned(&mut child, &process_group);
                discard_pipe_readers(output_reader, error_reader);
                return Err(cleanup.err().unwrap_or(reason));
            }
            next_resource_sample = Instant::now() + RESOURCE_SAMPLE_INTERVAL;
        }
        if let Some(sample) = sample_working_set(&child) {
            peak_working_set_bytes =
                Some(peak_working_set_bytes.map_or(sample, |prior: u64| prior.max(sample)));
        }
        if too_large.load(Ordering::SeqCst) {
            let cleanup = terminate_owned(&mut child, &process_group);
            discard_pipe_readers(output_reader, error_reader);
            return Err(cleanup
                .err()
                .unwrap_or("benchmark output exceeded the supported bound"));
        }
        if cancel_requested.load(Ordering::SeqCst) {
            let cleanup = terminate_owned(&mut child, &process_group);
            discard_pipe_readers(output_reader, error_reader);
            return Err(cleanup.err().unwrap_or("benchmark was canceled"));
        }
        if started.elapsed() >= timeout {
            let cleanup = terminate_owned(&mut child, &process_group);
            discard_pipe_readers(output_reader, error_reader);
            return Err(cleanup.err().unwrap_or("benchmark exceeded its time limit"));
        }

        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(POLL_INTERVAL),
            Err(_) => {
                let cleanup = terminate_owned(&mut child, &process_group);
                discard_pipe_readers(output_reader, error_reader);
                return Err(cleanup
                    .err()
                    .unwrap_or("benchmark process status could not be read"));
            }
        }
    };

    // Terminate the owned group, then drain its pipes only for a bounded time.
    terminate_group(&process_group);
    let drain_deadline = Instant::now() + PIPE_DRAIN_TIMEOUT;
    let stdout = finish_pipe_reader_until(output_reader, drain_deadline)?;
    finish_error_reader_until(error_reader, drain_deadline)?;
    if too_large.load(Ordering::SeqCst) {
        return Err("benchmark output exceeded the supported bound");
    }
    if !status.success() {
        return Err("benchmark runtime exited unsuccessfully");
    }

    let working_set_source = if peak_working_set_bytes.is_some() {
        working_set_source()
    } else {
        "unavailable"
    };
    Ok(ProcessOutput {
        stdout,
        elapsed: started.elapsed(),
        peak_working_set_bytes,
        working_set_source,
    })
}

fn start_pipe_reader<R: Read + Send + 'static>(
    mut pipe: R,
    retain: bool,
    too_large: Arc<AtomicBool>,
) -> std::io::Result<JoinHandle<Result<Option<Vec<u8>>, ()>>> {
    thread::Builder::new().spawn(move || {
        let mut output = if retain {
            Vec::with_capacity(CAPTURE_LIMIT_BYTES.min(16 * 1024))
        } else {
            Vec::new()
        };
        let mut total = 0usize;
        let mut buffer = [0u8; 8192];
        loop {
            let read = match pipe.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(()),
            };
            let prior_total = total;
            total = total.saturating_add(read);
            if total > CAPTURE_LIMIT_BYTES {
                too_large.store(true, Ordering::SeqCst);
            }
            if retain && prior_total < CAPTURE_LIMIT_BYTES {
                let retained = read.min(CAPTURE_LIMIT_BYTES - prior_total);
                output.extend_from_slice(&buffer[..retained]);
            }
        }
        Ok(retain.then_some(output))
    })
}

fn finish_pipe_reader_until(
    reader: JoinHandle<Result<Option<Vec<u8>>, ()>>,
    deadline: Instant,
) -> Result<Vec<u8>, &'static str> {
    join_pipe_reader_until(reader, deadline, "benchmark output reader failed")?
        .ok_or("benchmark output reader returned no data")
}

#[cfg(test)]
fn finish_pipe_reader_with_timeout(
    reader: JoinHandle<Result<Option<Vec<u8>>, ()>>,
    timeout: Duration,
) -> Result<Vec<u8>, &'static str> {
    finish_pipe_reader_until(reader, Instant::now() + timeout)
}

fn finish_error_reader_until(
    reader: JoinHandle<Result<Option<Vec<u8>>, ()>>,
    deadline: Instant,
) -> Result<(), &'static str> {
    join_pipe_reader_until(reader, deadline, "benchmark error reader failed").map(|_| ())
}

fn join_pipe_reader_until(
    reader: JoinHandle<Result<Option<Vec<u8>>, ()>>,
    deadline: Instant,
    reader_failure: &'static str,
) -> Result<Option<Vec<u8>>, &'static str> {
    while !reader.is_finished() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("benchmark output pipes did not close within the bounded drain time");
        }
        thread::sleep(POLL_INTERVAL.min(remaining));
    }
    let output = reader
        .join()
        .map_err(|_| reader_failure)?
        .map_err(|_| reader_failure)?;
    Ok(output)
}

fn discard_pipe_reader(reader: JoinHandle<Result<Option<Vec<u8>>, ()>>, deadline: Instant) {
    let _ = join_pipe_reader_until(reader, deadline, "benchmark output reader failed");
}

fn discard_pipe_readers(
    output_reader: JoinHandle<Result<Option<Vec<u8>>, ()>>,
    error_reader: JoinHandle<Result<Option<Vec<u8>>, ()>>,
) {
    let deadline = Instant::now() + PIPE_DRAIN_TIMEOUT;
    discard_pipe_reader(output_reader, deadline);
    discard_pipe_reader(error_reader, deadline);
}

fn spawn_owned(command: &mut Command) -> Result<(Child, OwnedProcessGroup), &'static str> {
    #[cfg(windows)]
    {
        let group = OwnedProcessGroup::new()?;
        let mut child = spawn_suspended(command)?;
        if group.assign(&child).is_err() {
            return Err(terminate_owned(&mut child, &group)
                .err()
                .unwrap_or("benchmark process could not be placed in its owned job"));
        }
        if resume_suspended(&child).is_err() {
            return Err(terminate_owned(&mut child, &group)
                .err()
                .unwrap_or("benchmark process could not be resumed after containment"));
        }
        Ok((child, group))
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
        #[cfg(target_os = "linux")]
        // SAFETY: the pre-exec callback only calls prctl and reads errno on failure.
        unsafe {
            command.pre_exec(|| {
                // SAFETY: PR_SET_NO_NEW_PRIVS accepts these scalar arguments.
                if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == -1 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(())
                }
            });
        }
        let child = command
            .spawn()
            .map_err(|_| "selected benchmark runtime could not be started")?;
        let group = OwnedProcessGroup {
            process_id: child.id(),
        };
        Ok((child, group))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let child = command
            .spawn()
            .map_err(|_| "selected benchmark runtime could not be started")?;
        Ok((child, OwnedProcessGroup))
    }
}

#[cfg(windows)]
fn spawn_suspended(command: &mut Command) -> Result<Child, &'static str> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_SUSPENDED;

    command.creation_flags(CREATE_SUSPENDED);
    command
        .spawn()
        .map_err(|_| "selected benchmark runtime could not be started")
}

#[cfg(windows)]
fn resume_suspended(child: &Child) -> Result<(), ()> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

    // The child is created suspended, so its primary thread is the only
    // thread owned by its PID until this function resumes it.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(());
    }

    let thread_id = unsafe {
        let mut entry = THREADENTRY32 {
            dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
            ..THREADENTRY32::default()
        };
        let mut found = None;
        let mut available = Thread32First(snapshot, &mut entry);
        while available != 0 {
            if entry.th32OwnerProcessID == child.id() {
                found = Some(entry.th32ThreadID);
                break;
            }
            available = Thread32Next(snapshot, &mut entry);
        }
        found
    };
    unsafe { CloseHandle(snapshot) };
    let thread_id = thread_id.ok_or(())?;

    let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, thread_id) };
    if thread.is_null() {
        return Err(());
    }
    let prior_suspend_count = unsafe { ResumeThread(thread) };
    unsafe { CloseHandle(thread) };
    if prior_suspend_count == 1 {
        Ok(())
    } else {
        Err(())
    }
}

#[cfg(windows)]
struct OwnedProcessGroup(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl OwnedProcessGroup {
    fn new() -> Result<Self, &'static str> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err("benchmark process containment could not be created");
        }
        let mut information = unsafe { std::mem::zeroed::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() };
        information.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let set = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &information as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            unsafe { CloseHandle(handle) };
            return Err("benchmark process containment could not be configured");
        }
        Ok(Self(handle))
    }

    fn assign(&self, child: &Child) -> Result<(), ()> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        let assigned = unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle()) };
        if assigned == 0 {
            Err(())
        } else {
            Ok(())
        }
    }
}

#[cfg(windows)]
impl Drop for OwnedProcessGroup {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        unsafe { CloseHandle(self.0) };
    }
}

#[cfg(unix)]
struct OwnedProcessGroup {
    process_id: u32,
}

#[cfg(not(any(unix, windows)))]
struct OwnedProcessGroup;

fn terminate_owned(child: &mut Child, group: &OwnedProcessGroup) -> Result<(), &'static str> {
    terminate_group(group);
    let _ = child.kill();
    wait_for_process_exit(child, PROCESS_TERMINATION_TIMEOUT)
}

fn wait_for_process_exit(child: &mut Child, timeout: Duration) -> Result<(), &'static str> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) => {}
            Err(_) => return Err("benchmark process status could not be read during cleanup"),
        }

        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err("benchmark process did not terminate within the bounded cleanup time");
        }
        thread::sleep(POLL_INTERVAL.min(remaining));
    }
}

#[cfg(windows)]
fn terminate_group(group: &OwnedProcessGroup) {
    use windows_sys::Win32::System::JobObjects::TerminateJobObject;
    unsafe { TerminateJobObject(group.0, 1) };
}

#[cfg(unix)]
fn terminate_group(group: &OwnedProcessGroup) {
    if let Ok(process_id) = i32::try_from(group.process_id) {
        // SAFETY: a negative PID addresses only the process group created for
        // this explicitly spawned child; no user-supplied identifier is used.
        unsafe { libc::kill(-process_id, libc::SIGKILL) };
    }
}

#[cfg(not(any(unix, windows)))]
fn terminate_group(_group: &OwnedProcessGroup) {}

#[cfg(windows)]
fn sample_working_set(child: &Child) -> Option<u64> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    let mut counters = std::mem::MaybeUninit::<PROCESS_MEMORY_COUNTERS>::zeroed();
    unsafe { (*counters.as_mut_ptr()).cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32 };
    // SAFETY: the child handle is valid while Child is owned here and the
    // initialized counter buffer has exactly the size supplied to the API.
    let succeeded = unsafe {
        K32GetProcessMemoryInfo(
            child.as_raw_handle(),
            counters.as_mut_ptr(),
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
    };
    if succeeded == 0 {
        None
    } else {
        // SAFETY: the API succeeded and initialized the complete structure.
        let counters = unsafe { counters.assume_init() };
        Some(counters.PeakWorkingSetSize as u64)
    }
}

#[cfg(target_os = "linux")]
fn sample_working_set(child: &Child) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{}/status", child.id())).ok()?;
    let high_water_kib = status.lines().find_map(|line| {
        let value = line.strip_prefix("VmHWM:")?.split_whitespace().next()?;
        value.parse::<u64>().ok()
    })?;
    high_water_kib.checked_mul(1024)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn sample_working_set(_child: &Child) -> Option<u64> {
    None
}

#[cfg(not(any(unix, windows)))]
fn sample_working_set(_child: &Child) -> Option<u64> {
    None
}

fn working_set_source() -> &'static str {
    #[cfg(windows)]
    {
        "windows_process_peak_working_set"
    }
    #[cfg(target_os = "linux")]
    {
        "linux_proc_status_vm_hwm"
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        "unavailable"
    }
    #[cfg(not(any(unix, windows)))]
    {
        "unavailable"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::{self, Receiver, SyncSender};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[cfg(target_os = "linux")]
    #[test]
    fn disk_query_uses_the_selected_file_path_on_linux() {
        let selected_file = std::path::Path::new("/models/separate-mount/model.gguf");
        assert_eq!(
            filesystem_query_path_for_selected_file(selected_file),
            selected_file
        );
    }

    #[cfg(windows)]
    #[test]
    fn disk_query_uses_the_parent_directory_on_windows() {
        let selected_file = std::path::Path::new(r"C:\models\model.gguf");
        assert_eq!(
            filesystem_query_path_for_selected_file(selected_file),
            std::path::Path::new(r"C:\models")
        );
    }

    fn request() -> Request {
        Request {
            runtime: PathBuf::from("LOCAL_RUNTIME_PATH"),
            model: PathBuf::from("LOCAL_MODEL_PATH.gguf"),
            prompt_tokens: 64,
            generation_tokens: 32,
            repetitions: 2,
            threads: 3,
            gpu_layers: 0,
            timeout_seconds: 120,
        }
    }

    fn test_model_header() -> [u8; 24] {
        let mut header = [0u8; 24];
        header[..4].copy_from_slice(b"GGUF");
        header[4..8].copy_from_slice(&3u32.to_le_bytes());
        header[8..16].copy_from_slice(&0u64.to_le_bytes());
        header[16..24].copy_from_slice(&0u64.to_le_bytes());
        header
    }

    fn test_artifact_path(prefix: &str, extension: &str) -> PathBuf {
        let executable = std::env::current_exe().expect("test executable should be available");
        let directory = executable
            .parent()
            .expect("test executable should have a parent directory");
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be valid")
            .as_nanos();

        directory.join(format!(
            "{prefix}-{}-{timestamp}.{extension}",
            std::process::id()
        ))
    }

    fn test_command(script: &str) -> Command {
        #[cfg(windows)]
        {
            let mut command = Command::new("powershell.exe");
            command.args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                script,
            ]);
            command
        }
        #[cfg(unix)]
        {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", script]);
            command
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_spawned_child_has_no_new_privs() {
        let mut command = test_command("grep -q '^NoNewPrivs:[[:space:]]*1$' /proc/self/status");
        let (mut child, _group) = spawn_owned(&mut command).expect("synthetic child should start");
        let status = child.wait().expect("synthetic child should exit");
        assert!(
            status.success(),
            "benchmark child must have no_new_privs before exec"
        );
    }

    #[test]
    fn cancellation_arriving_during_handler_registration_is_preserved() {
        let cancellation = AtomicBool::new(false);
        initialize_cancellation(&cancellation, || {
            cancellation.store(true, Ordering::SeqCst);
            Ok(())
        })
        .expect("synthetic handler registration should succeed");

        assert!(cancellation.load(Ordering::SeqCst));
    }

    struct BlockingReader {
        started: Option<SyncSender<()>>,
        release: Receiver<()>,
        finished: SyncSender<()>,
    }

    impl Drop for BlockingReader {
        fn drop(&mut self) {
            let _ = self.finished.send(());
        }
    }

    impl Read for BlockingReader {
        fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
            if let Some(started) = self.started.take() {
                let _ = started.send(());
            }
            let _ = self.release.recv();
            Ok(0)
        }
    }

    #[test]
    fn pipe_reader_join_returns_when_pipe_does_not_close_within_bound() {
        let (started_sender, started) = mpsc::sync_channel(1);
        let (release, release_receiver) = mpsc::sync_channel(1);
        let (finished_sender, finished) = mpsc::sync_channel(1);
        let reader = BlockingReader {
            started: Some(started_sender),
            release: release_receiver,
            finished: finished_sender,
        };
        let child_reader = start_pipe_reader(reader, true, Arc::new(AtomicBool::new(false)))
            .expect("synthetic pipe reader should start");
        started
            .recv_timeout(Duration::from_secs(1))
            .expect("synthetic reader should block in read");
        let release_timer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(500));
            let _ = release.send(());
        });

        let started_at = Instant::now();
        let result = finish_pipe_reader_with_timeout(child_reader, Duration::from_millis(50));
        let elapsed = started_at.elapsed();
        release_timer
            .join()
            .expect("test reader release timer should finish");
        finished
            .recv_timeout(Duration::from_secs(1))
            .expect("detached test reader should finish after release");
        assert_eq!(
            result.unwrap_err(),
            "benchmark output pipes did not close within the bounded drain time"
        );
        assert!(
            elapsed < Duration::from_millis(250),
            "reader drain should finish before the synthetic pipe closes"
        );
    }

    #[test]
    fn benchmark_arguments_are_fixed_and_local() {
        let args: Vec<_> = benchmark_arguments(&request())
            .into_iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "-m",
                "LOCAL_MODEL_PATH.gguf",
                "-p",
                "64",
                "-n",
                "32",
                "-r",
                "2",
                "-t",
                "3",
                "-ngl",
                "0",
                "-o",
                "json",
                "--no-warmup",
            ]
        );
    }

    #[test]
    fn process_output_is_bounded_and_never_returns_stderr() {
        let script = if cfg!(windows) {
            "[Console]::Out.Write('safe-output'); [Console]::Error.Write('private-error')"
        } else {
            "printf 'safe-output'; printf 'private-error' >&2"
        };
        let output = execute_command(
            test_command(script),
            Duration::from_secs(5),
            &AtomicBool::new(false),
        )
        .expect("small local synthetic child should succeed");
        assert_eq!(output.stdout, b"safe-output");
        assert!(
            output.peak_working_set_bytes.is_none() || output.working_set_source != "unavailable"
        );
    }

    #[test]
    fn process_output_overflow_terminates_the_owned_child() {
        let script = if cfg!(windows) {
            "[Console]::Out.Write('x' * 1048577)"
        } else {
            "head -c 1048577 /dev/zero"
        };
        assert_eq!(
            execute_command(
                test_command(script),
                Duration::from_secs(5),
                &AtomicBool::new(false),
            )
            .unwrap_err(),
            "benchmark output exceeded the supported bound"
        );
    }

    #[test]
    fn process_timeout_terminates_and_reaps_the_owned_child() {
        let script = if cfg!(windows) {
            "Start-Sleep -Seconds 30"
        } else {
            "sleep 30"
        };
        let started = Instant::now();
        assert_eq!(
            execute_command(
                test_command(script),
                Duration::from_millis(150),
                &AtomicBool::new(false),
            )
            .unwrap_err(),
            "benchmark exceeded its time limit"
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn process_reaping_wait_returns_when_child_does_not_exit_within_bound() {
        let script = if cfg!(windows) {
            "Start-Sleep -Seconds 30"
        } else {
            "sleep 30"
        };
        let mut child = test_command(script)
            .spawn()
            .expect("synthetic child should start");
        let started = Instant::now();
        let result = wait_for_process_exit(&mut child, Duration::from_millis(50));
        let elapsed = started.elapsed();

        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(
            result.unwrap_err(),
            "benchmark process did not terminate within the bounded cleanup time"
        );
        assert!(
            elapsed < Duration::from_millis(250),
            "process reaping wait should finish within its requested bound"
        );
    }

    #[test]
    fn process_cancellation_terminates_the_owned_child() {
        let script = if cfg!(windows) {
            "Start-Sleep -Seconds 30"
        } else {
            "sleep 30"
        };
        let cancellation = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&cancellation);
        let setter = thread::spawn(move || {
            thread::sleep(Duration::from_millis(75));
            signal.store(true, Ordering::SeqCst);
        });
        assert_eq!(
            execute_command(test_command(script), Duration::from_secs(5), &cancellation)
                .unwrap_err(),
            "benchmark was canceled"
        );
        setter
            .join()
            .expect("test cancellation thread should finish");
    }

    #[cfg(windows)]
    #[test]
    fn windows_child_stays_suspended_until_after_job_assignment() {
        use std::fs;

        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }

        let marker = test_artifact_path("suspended-child", "tmp");
        let _cleanup = Cleanup(marker.clone());
        let path = marker.to_string_lossy().replace('\'', "''");
        let script = format!("Set-Content -LiteralPath '{path}' -Value started");
        let mut command = test_command(&script);
        let mut child = spawn_suspended(&mut command)
            .expect("synthetic process should start in a suspended state");

        assert!(child
            .try_wait()
            .expect("suspended process status should be readable")
            .is_none());
        assert!(!marker.exists(), "child code ran before job assignment");

        let group = OwnedProcessGroup::new().expect("test job object should be created");
        group
            .assign(&child)
            .expect("suspended process should join the test job");
        resume_suspended(&child).expect("owned process should resume after job assignment");
        let status = child.wait().expect("resumed test process should be reaped");

        assert!(status.success());
        assert!(
            marker.is_file(),
            "child code should run after it is resumed"
        );
    }

    #[test]
    fn nonzero_runtime_exit_does_not_expose_child_output() {
        let script = if cfg!(windows) {
            "[Console]::Error.Write('private-runtime-output'); exit 7"
        } else {
            "printf 'private-runtime-output' >&2; exit 7"
        };
        assert_eq!(
            execute_command(
                test_command(script),
                Duration::from_secs(5),
                &AtomicBool::new(false),
            )
            .unwrap_err(),
            "benchmark runtime exited unsuccessfully"
        );
    }

    #[test]
    fn runtime_command_removes_arbitrary_credentials_from_environment() {
        let script = if cfg!(windows) {
            "if ($env:NODECALIPER_TEST_SECRET) { exit 9 }; [Console]::Out.Write('absent')"
        } else {
            r#"test -z "$NODECALIPER_TEST_SECRET" || exit 9; printf absent"#
        };
        let mut command = test_command(script);
        command.env("NODECALIPER_TEST_SECRET", "synthetic-only");
        isolate_runtime_environment(&mut command);
        let output =
            execute_command(command, Duration::from_secs(5), &AtomicBool::new(false)).unwrap();
        assert_eq!(output.stdout, b"absent");
        let selected = request();
        let command = benchmark_command(&selected, &selected.runtime);
        assert!(!command
            .get_envs()
            .any(|(key, _)| key == "HF_TOKEN" || key == "AWS_SECRET_ACCESS_KEY"));
    }

    #[test]
    fn resource_guard_refusal_prevents_launch_and_stops_owned_child() {
        let script = if cfg!(windows) {
            "Start-Sleep -Seconds 5"
        } else {
            "sleep 5"
        };
        let mut samples = 0;
        let result = execute_command_monitored(
            test_command(script),
            Duration::from_secs(10),
            &AtomicBool::new(false),
            || {
                samples += 1;
                if samples == 1 {
                    Ok(())
                } else {
                    Err("synthetic memory reserve crossed")
                }
            },
        );
        assert_eq!(result.unwrap_err(), "synthetic memory reserve crossed");
        assert_eq!(samples, 2);
        let denied = execute_command_monitored(
            test_command(script),
            Duration::from_secs(10),
            &AtomicBool::new(false),
            || Err("synthetic admission denied"),
        );
        assert_eq!(denied.unwrap_err(), "synthetic admission denied");
    }

    #[test]
    fn benchmark_command_uses_the_preflight_resolved_runtime_path() {
        let mut selected = request();
        #[cfg(windows)]
        {
            selected.runtime = std::env::current_exe()
                .expect("test executable should be available as a runtime fixture");
        }
        #[cfg(not(windows))]
        {
            selected.runtime = PathBuf::from("Cargo.toml");
        }
        let expected = std::fs::canonicalize(&selected.runtime)
            .expect("test runtime fixture should resolve to an absolute path");
        let resolved = resolve_runtime_path(&selected.runtime)
            .expect("selected runtime should resolve to its checked absolute path");

        assert_eq!(resolved, expected);
        let command = benchmark_command(&selected, &resolved);
        let actual = PathBuf::from(command.get_program());

        assert_eq!(actual, expected);
    }

    #[cfg(unix)]
    #[test]
    fn relative_runtime_path_is_canonicalized_before_command_creation() {
        let mut selected = request();
        selected.runtime = PathBuf::from("src/main.rs");
        let resolved = resolve_runtime_path(&selected.runtime)
            .expect("relative runtime path should resolve to an absolute path");
        let expected = std::fs::canonicalize(&selected.runtime).expect("runtime should resolve");
        let command = benchmark_command(&selected, &resolved);

        assert_eq!(resolved, expected);
        assert_eq!(PathBuf::from(command.get_program()), expected);
    }

    #[cfg(windows)]
    #[test]
    fn windows_runtime_requires_an_exe_extension() {
        let extensionless = std::env::current_exe()
            .expect("test executable should be available as a runtime fixture")
            .with_extension("");

        assert_eq!(
            resolve_runtime_path(&extensionless).unwrap_err(),
            "selected runtime must be a Windows executable file"
        );
    }

    #[test]
    fn synthetic_local_runtime_completes_the_full_bounded_report_path() {
        use std::fs;

        struct OwnedModel(PathBuf);
        impl Drop for OwnedModel {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }

        let model_path = test_artifact_path("benchmark-complete", "gguf");
        let _cleanup = OwnedModel(model_path.clone());
        fs::write(&model_path, test_model_header()).expect("test model fixture should be created");
        let mut selected = request();
        selected.model = model_path;
        let row = |prompt, generated, avg_ns, avg_ts| {
            format!(
                r#"{{"build_commit":"deadbeef","build_number":123,"model_filename":"PRIVATE_MODEL_PATH","cpu_info":"PRIVATE_CPU_TEXT","gpu_info":"PRIVATE_GPU_TEXT","n_prompt":{prompt},"n_gen":{generated},"n_gpu_layers":0,"avg_ns":{avg_ns},"stddev_ns":0,"avg_ts":{avg_ts},"stddev_ts":0,"samples_ns":[{avg_ns},{avg_ns}],"samples_ts":[{avg_ts},{avg_ts}]}}"#
            )
        };
        let json = format!(
            "[{},{}]",
            row(64, 0, 1_000_000, 64_000.0),
            row(0, 32, 2_000_000, 16_000.0)
        );
        let script = if cfg!(windows) {
            format!("[Console]::Out.Write('{json}')")
        } else {
            format!("printf '%s' '{json}'")
        };
        let preflight = Preflight {
            runtime_path: selected.runtime.clone(),
            model_bytes: 24,
            model_header: crate::model::parse_gguf_header(&test_model_header()).unwrap(),
            required_bytes: 1_610_612_760,
            available_bytes: 2_000_000_000,
            available_commit_bytes: 2_000_000_000,
            available_disk_bytes: 3_000_000_000,
        };
        let report = complete_run(
            &selected,
            preflight,
            test_command(&script),
            &AtomicBool::new(false),
            || Ok(()),
        )
        .expect("synthetic runtime output should produce a bounded report");

        assert_eq!(report.runtime_build_commit, "deadbeef");
        assert_eq!(report.prompt.avg_ns, 1_000_000);
        assert_eq!(report.prompt.stddev_ns, 0);
        assert_eq!(report.prompt.avg_tokens_per_second, 64_000.0);
        assert_eq!(report.generation.avg_ns, 2_000_000);
        assert_eq!(report.generation.stddev_ns, 0);
        assert_eq!(report.generation.avg_tokens_per_second, 16_000.0);
        assert_eq!(report.model_bytes, 24);
        let serialized = crate::output::benchmark_json(
            &report,
            &crate::gpu_inventory::Inventory::unavailable("test_source"),
        );
        assert!(!serialized.contains("PRIVATE_MODEL_PATH"));
        assert!(!serialized.contains("PRIVATE_CPU_TEXT"));
        assert!(!serialized.contains("PRIVATE_GPU_TEXT"));
    }

    #[test]
    fn changed_model_size_before_launch_prevents_runtime_spawn() {
        use std::fs;

        struct OwnedArtifacts(PathBuf, PathBuf);
        impl Drop for OwnedArtifacts {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
                let _ = fs::remove_file(&self.1);
            }
        }

        let model_path = test_artifact_path("benchmark-raced-model", "gguf");
        let marker_path = test_artifact_path("benchmark-raced-runtime", "tmp");
        let _cleanup = OwnedArtifacts(model_path.clone(), marker_path.clone());
        fs::write(&model_path, test_model_header()).expect("test model fixture should be created");

        let mut selected = request();
        selected.model = model_path.clone();
        let preflight = Preflight {
            runtime_path: selected.runtime.clone(),
            model_bytes: 24,
            model_header: crate::model::parse_gguf_header(&test_model_header()).unwrap(),
            required_bytes: 1_610_612_760,
            available_bytes: 2_000_000_000,
            available_commit_bytes: 2_000_000_000,
            available_disk_bytes: 3_000_000_000,
        };
        let mut changed_header = test_model_header().to_vec();
        changed_header.push(0);
        fs::write(&model_path, changed_header).expect("test model fixture should be changed");

        let marker = marker_path.to_string_lossy().replace('\'', "''");
        let script = if cfg!(windows) {
            format!("Set-Content -LiteralPath '{marker}' -Value started")
        } else {
            format!("printf started > '{marker}'")
        };
        let result = complete_run(
            &selected,
            preflight,
            test_command(&script),
            &AtomicBool::new(false),
            || Ok(()),
        );

        assert!(matches!(
            result,
            Err("selected model changed before runtime launch")
        ));
        assert!(!marker_path.exists(), "runtime command must not be spawned");
    }

    #[test]
    fn same_size_invalid_model_header_before_launch_prevents_runtime_spawn() {
        use std::fs;

        struct OwnedArtifacts(PathBuf, PathBuf);
        impl Drop for OwnedArtifacts {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
                let _ = fs::remove_file(&self.1);
            }
        }

        let model_path = test_artifact_path("benchmark-same-size-model", "gguf");
        let marker_path = test_artifact_path("benchmark-same-size-runtime", "tmp");
        let _cleanup = OwnedArtifacts(model_path.clone(), marker_path.clone());
        fs::write(&model_path, test_model_header()).expect("test model fixture should be created");

        let mut selected = request();
        selected.model = model_path.clone();
        let preflight = Preflight {
            runtime_path: selected.runtime.clone(),
            model_bytes: 24,
            model_header: crate::model::parse_gguf_header(&test_model_header()).unwrap(),
            required_bytes: 1_610_612_760,
            available_bytes: 2_000_000_000,
            available_commit_bytes: 2_000_000_000,
            available_disk_bytes: 3_000_000_000,
        };
        let mut changed_header = test_model_header().to_vec();
        changed_header[0..4].copy_from_slice(b"NOPE");
        fs::write(&model_path, changed_header).expect("test model fixture should be changed");

        let marker = marker_path.to_string_lossy().replace('\'', "''");
        let script = if cfg!(windows) {
            format!("Set-Content -LiteralPath '{marker}' -Value started")
        } else {
            format!("printf started > '{marker}'")
        };
        let result = complete_run(
            &selected,
            preflight,
            test_command(&script),
            &AtomicBool::new(false),
            || Ok(()),
        );

        assert!(matches!(
            result,
            Err("selected model changed before runtime launch")
        ));
        assert!(!marker_path.exists(), "runtime command must not be spawned");
    }

    #[test]
    fn memory_preflight_requires_known_sufficient_headroom_before_spawn() {
        use std::fs::{self, OpenOptions};
        use std::io::Write;

        struct OwnedModel(PathBuf);
        impl Drop for OwnedModel {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }

        let path = test_artifact_path("benchmark-preflight", "gguf");
        let _cleanup = OwnedModel(path.clone());
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .expect("test-owned model fixture should be created");
        let header = test_model_header().to_vec();
        file.write_all(&header)
            .expect("test-owned model header should be written");
        drop(file);

        let mut selected = request();
        #[cfg(windows)]
        {
            selected.runtime = std::env::current_exe()
                .expect("test executable should be available as a runtime fixture");
        }
        #[cfg(not(windows))]
        {
            selected.runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        }
        selected.model = path;
        let model_bytes = header.len() as u64;
        let required = model_bytes + (MEMORY_OVERHEAD_MIB + MEMORY_RESERVE_MIB) * 1_048_576;

        let accepted = validate_and_preflight(&selected, Some(required), Some(required))
            .expect("exact estimated memory boundary should pass");
        assert_eq!(accepted.model_bytes, model_bytes);
        assert_eq!(accepted.required_bytes, required);
        assert_eq!(accepted.available_bytes, required);
        assert!(validate_and_preflight(&selected, None, Some(required))
            .unwrap_err()
            .contains("unavailable"));
        assert!(
            validate_and_preflight(&selected, Some(required - 1), Some(required))
                .unwrap_err()
                .contains("exceeds available")
        );

        let mut missing_runtime = request();
        #[cfg(windows)]
        {
            missing_runtime.runtime = selected.model.with_file_name("missing-runtime.exe");
        }
        #[cfg(not(windows))]
        {
            missing_runtime.runtime = selected.model.with_extension("missing-runtime");
        }
        missing_runtime.model = selected.model.clone();
        assert!(
            validate_and_preflight(&missing_runtime, Some(required), Some(required))
                .unwrap_err()
                .contains("runtime cannot be inspected")
        );

        let mut invalid_header = header;
        invalid_header[0..4].copy_from_slice(b"NOPE");
        fs::write(&selected.model, invalid_header)
            .expect("test fixture should be changed to an invalid header");
        assert!(
            validate_and_preflight(&selected, Some(required), Some(required))
                .unwrap_err()
                .contains("unsupported model header")
        );
    }

    #[test]
    fn commit_and_disk_preflight_require_known_sufficient_headroom() {
        let required_memory_bytes = 4096;
        assert_eq!(
            validate_commit_and_disk_headroom(
                required_memory_bytes,
                Some(required_memory_bytes),
                Some(DISK_RESERVE_BYTES),
            ),
            Ok(())
        );
        assert!(validate_commit_and_disk_headroom(
            required_memory_bytes,
            None,
            Some(DISK_RESERVE_BYTES),
        )
        .unwrap_err()
        .contains("commit headroom is unavailable"));
        assert!(validate_commit_and_disk_headroom(
            required_memory_bytes,
            Some(required_memory_bytes - 1),
            Some(DISK_RESERVE_BYTES),
        )
        .unwrap_err()
        .contains("exceeds available OS commit"));
        assert!(validate_commit_and_disk_headroom(
            required_memory_bytes,
            Some(required_memory_bytes),
            None,
        )
        .unwrap_err()
        .contains("disk headroom is unavailable"));
        assert!(validate_commit_and_disk_headroom(
            required_memory_bytes,
            Some(required_memory_bytes),
            Some(DISK_RESERVE_BYTES - 1),
        )
        .unwrap_err()
        .contains("less than 1 GiB"));
    }
}
