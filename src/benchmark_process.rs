// SPDX-License-Identifier: MPL-2.0

use crate::assessment::{self, BudgetStatus};
use crate::benchmark::{self, Request, ResultReport};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MEMORY_OVERHEAD_MIB: u64 = 512;
const MEMORY_RESERVE_MIB: u64 = 1024;
const CAPTURE_LIMIT_BYTES: usize = benchmark::MAX_RUNTIME_OUTPUT_BYTES;
const POLL_INTERVAL: Duration = Duration::from_millis(25);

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
    model_bytes: u64,
    required_bytes: u64,
    available_bytes: u64,
}

pub fn run(request: &Request, available_memory: Option<u64>) -> Result<ResultReport, &'static str> {
    register_ctrl_c_handler()?;
    CANCEL_REQUESTED.store(false, Ordering::SeqCst);

    let preflight = validate_and_preflight(request, available_memory)?;
    let command = benchmark_command(request);
    complete_run(request, preflight, command, &CANCEL_REQUESTED)
}

fn complete_run(
    request: &Request,
    preflight: Preflight,
    command: Command,
    cancel_requested: &AtomicBool,
) -> Result<ResultReport, &'static str> {
    let output = execute_command(
        command,
        Duration::from_secs(request.timeout_seconds),
        cancel_requested,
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
        runtime_build_commit: metrics.build_commit,
        runtime_build_number: metrics.build_number,
        prompt: metrics.prompt,
        generation: metrics.generation,
        process_elapsed_millis: u64::try_from(output.elapsed.as_millis()).unwrap_or(u64::MAX),
        process_peak_working_set_bytes: output.peak_working_set_bytes,
        working_set_source: output.working_set_source,
    })
}

fn validate_and_preflight(
    request: &Request,
    available_memory: Option<u64>,
) -> Result<Preflight, &'static str> {
    let runtime = std::fs::symlink_metadata(&request.runtime)
        .map_err(|_| "selected runtime cannot be inspected")?;
    if !runtime.file_type().is_file() {
        return Err("selected runtime must be a regular local file");
    }

    let model_metadata = std::fs::symlink_metadata(&request.model)
        .map_err(|_| "selected model file cannot be inspected")?;
    if !model_metadata.file_type().is_file() || model_metadata.len() == 0 {
        return Err("selected model must be a nonempty regular local file");
    }
    crate::model::inspect_file(&request.model)?;
    let confirmed_model_metadata = std::fs::symlink_metadata(&request.model)
        .map_err(|_| "selected model file changed during inspection")?;
    if !confirmed_model_metadata.file_type().is_file()
        || confirmed_model_metadata.len() == 0
        || confirmed_model_metadata.len() != model_metadata.len()
    {
        return Err("selected model file changed during inspection");
    }

    let estimate = assessment::evaluate(
        confirmed_model_metadata.len(),
        MEMORY_OVERHEAD_MIB,
        MEMORY_RESERVE_MIB,
        available_memory,
    )?;
    match estimate.status {
        BudgetStatus::WithinEstimatedBudget => Ok(Preflight {
            model_bytes: estimate.model_bytes,
            required_bytes: estimate.required_bytes,
            available_bytes: estimate
                .available_bytes
                .ok_or("available physical memory is unavailable")?,
        }),
        BudgetStatus::ExceedsEstimatedBudget => {
            Err("estimated memory requirement exceeds available physical memory; benchmark was not started")
        }
        BudgetStatus::Unverified => {
            Err("available physical memory is unavailable; benchmark was not started")
        }
    }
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

fn benchmark_command(request: &Request) -> Command {
    let mut command = Command::new(&request.runtime);
    command
        .args(benchmark_arguments(request))
        .env_remove("HF_TOKEN")
        .env_remove("HF_HUB_TOKEN")
        .env_remove("HUGGING_FACE_HUB_TOKEN");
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

fn execute_command(
    mut command: Command,
    timeout: Duration,
    cancel_requested: &AtomicBool,
) -> Result<ProcessOutput, &'static str> {
    if cancel_requested.load(Ordering::SeqCst) {
        return Err("benchmark was canceled before it started");
    }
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
            terminate_owned(&mut child, &process_group);
            return Err("benchmark output pipes could not be created");
        }
    };

    let too_large = Arc::new(AtomicBool::new(false));
    let output_reader = match start_pipe_reader(output, true, Arc::clone(&too_large)) {
        Ok(reader) => reader,
        Err(_) => {
            terminate_owned(&mut child, &process_group);
            return Err("benchmark output reader could not be started");
        }
    };
    let error_reader = match start_pipe_reader(errors, false, Arc::clone(&too_large)) {
        Ok(reader) => reader,
        Err(_) => {
            terminate_owned(&mut child, &process_group);
            let _ = output_reader.join();
            return Err("benchmark output reader could not be started");
        }
    };

    let mut peak_working_set_bytes = None;
    let status = loop {
        if let Some(sample) = sample_working_set(&child) {
            peak_working_set_bytes =
                Some(peak_working_set_bytes.map_or(sample, |prior: u64| prior.max(sample)));
        }
        if too_large.load(Ordering::SeqCst) {
            terminate_owned(&mut child, &process_group);
            let _ = output_reader.join();
            let _ = error_reader.join();
            return Err("benchmark output exceeded the supported bound");
        }
        if cancel_requested.load(Ordering::SeqCst) {
            terminate_owned(&mut child, &process_group);
            let _ = output_reader.join();
            let _ = error_reader.join();
            return Err("benchmark was canceled");
        }
        if started.elapsed() >= timeout {
            terminate_owned(&mut child, &process_group);
            let _ = output_reader.join();
            let _ = error_reader.join();
            return Err("benchmark exceeded its time limit");
        }

        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(POLL_INTERVAL),
            Err(_) => {
                terminate_owned(&mut child, &process_group);
                let _ = output_reader.join();
                let _ = error_reader.join();
                return Err("benchmark process status could not be read");
            }
        }
    };

    // A runtime must not leave helper processes holding the captured pipes open.
    terminate_group(&process_group);
    let stdout = finish_pipe_reader(output_reader)?;
    finish_error_reader(error_reader)?;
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

fn finish_pipe_reader(
    reader: JoinHandle<Result<Option<Vec<u8>>, ()>>,
) -> Result<Vec<u8>, &'static str> {
    reader
        .join()
        .map_err(|_| "benchmark output reader failed")?
        .map_err(|_| "benchmark output reader failed")?
        .ok_or("benchmark output reader returned no data")
}

fn finish_error_reader(
    reader: JoinHandle<Result<Option<Vec<u8>>, ()>>,
) -> Result<(), &'static str> {
    reader
        .join()
        .map_err(|_| "benchmark error reader failed")?
        .map(|_| ())
        .map_err(|_| "benchmark error reader failed")
}

fn spawn_owned(command: &mut Command) -> Result<(Child, OwnedProcessGroup), &'static str> {
    #[cfg(windows)]
    {
        let group = OwnedProcessGroup::new()?;
        let child = command
            .spawn()
            .map_err(|_| "selected benchmark runtime could not be started")?;
        if group.assign(&child).is_err() {
            let mut child = child;
            terminate_owned(&mut child, &group);
            return Err("benchmark process could not be placed in its owned job");
        }
        Ok((child, group))
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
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

fn terminate_owned(child: &mut Child, group: &OwnedProcessGroup) {
    terminate_group(group);
    let _ = child.kill();
    let _ = child.wait();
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
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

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
    fn runtime_command_removes_known_hugging_face_token_variables() {
        let command = benchmark_command(&request());
        let removed: Vec<_> = command
            .get_envs()
            .filter(|&(_, value)| value.is_none())
            .map(|(key, _)| key.to_string_lossy().into_owned())
            .collect();
        for name in ["HF_TOKEN", "HF_HUB_TOKEN", "HUGGING_FACE_HUB_TOKEN"] {
            assert!(removed.iter().any(|value| value == name));
        }
    }

    #[test]
    fn synthetic_local_runtime_completes_the_full_bounded_report_path() {
        let selected = request();
        let row = |prompt, generated, avg_ns, avg_ts| {
            format!(
                r#"{{"build_commit":"deadbeef","build_number":123,"model_filename":"PRIVATE_MODEL_PATH","cpu_info":"PRIVATE_CPU_TEXT","gpu_info":"PRIVATE_GPU_TEXT","n_prompt":{prompt},"n_gen":{generated},"n_gpu_layers":0,"avg_ns":{avg_ns},"stddev_ns":10,"avg_ts":{avg_ts},"stddev_ts":0.5,"samples_ns":[{avg_ns},{avg_ns}],"samples_ts":[{avg_ts},{avg_ts}]}}"#
            )
        };
        let json = format!(
            "[{},{}]",
            row(64, 0, 1_000_000, 64.0),
            row(0, 32, 2_000_000, 32.0)
        );
        let script = if cfg!(windows) {
            format!("[Console]::Out.Write('{json}')")
        } else {
            format!("printf '%s' '{json}'")
        };
        let preflight = Preflight {
            model_bytes: 24,
            required_bytes: 1_610_612_760,
            available_bytes: 2_000_000_000,
        };
        let report = complete_run(
            &selected,
            preflight,
            test_command(&script),
            &AtomicBool::new(false),
        )
        .expect("synthetic runtime output should produce a bounded report");

        assert_eq!(report.runtime_build_commit, "deadbeef");
        assert_eq!(report.prompt.avg_ns, 1_000_000);
        assert_eq!(report.generation.avg_ns, 2_000_000);
        assert_eq!(report.model_bytes, 24);
        let serialized = crate::output::benchmark_json(&report);
        assert!(!serialized.contains("PRIVATE_MODEL_PATH"));
        assert!(!serialized.contains("PRIVATE_CPU_TEXT"));
        assert!(!serialized.contains("PRIVATE_GPU_TEXT"));
    }

    #[test]
    fn memory_preflight_requires_known_sufficient_headroom_before_spawn() {
        use std::fs::{self, OpenOptions};
        use std::io::Write;
        use std::time::{SystemTime, UNIX_EPOCH};

        struct OwnedModel(PathBuf);
        impl Drop for OwnedModel {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }

        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be valid")
            .as_nanos();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("benchmark-preflight-{timestamp}.gguf"));
        let _cleanup = OwnedModel(path.clone());
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .expect("test-owned model fixture should be created");
        let mut header = b"GGUF".to_vec();
        header.extend_from_slice(&3u32.to_le_bytes());
        header.extend_from_slice(&0u64.to_le_bytes());
        header.extend_from_slice(&0u64.to_le_bytes());
        file.write_all(&header)
            .expect("test-owned model header should be written");
        drop(file);

        let mut selected = request();
        selected.runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        selected.model = path;
        let model_bytes = header.len() as u64;
        let required = model_bytes + (MEMORY_OVERHEAD_MIB + MEMORY_RESERVE_MIB) * 1_048_576;

        let accepted = validate_and_preflight(&selected, Some(required))
            .expect("exact estimated memory boundary should pass");
        assert_eq!(accepted.model_bytes, model_bytes);
        assert_eq!(accepted.required_bytes, required);
        assert_eq!(accepted.available_bytes, required);
        assert!(validate_and_preflight(&selected, None)
            .unwrap_err()
            .contains("unavailable"));
        assert!(validate_and_preflight(&selected, Some(required - 1))
            .unwrap_err()
            .contains("exceeds available"));

        let mut missing_runtime = request();
        missing_runtime.runtime = selected.model.with_extension("missing-runtime");
        missing_runtime.model = selected.model.clone();
        assert!(validate_and_preflight(&missing_runtime, Some(required))
            .unwrap_err()
            .contains("runtime cannot be inspected"));

        let mut invalid_header = header;
        invalid_header[0..4].copy_from_slice(b"NOPE");
        fs::write(&selected.model, invalid_header)
            .expect("test fixture should be changed to an invalid header");
        assert!(validate_and_preflight(&selected, Some(required))
            .unwrap_err()
            .contains("unsupported model header"));
    }
}
