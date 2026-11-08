// SPDX-License-Identifier: MPL-2.0

#![deny(unsafe_op_in_unsafe_fn)]

mod assessment;
mod benchmark;
mod benchmark_process;
mod cli;
mod gpu_inventory;
mod hardware;
mod model;
mod model_metadata;
mod model_validate;
mod output;
mod probe;
mod resource_headroom;

use std::process::ExitCode;

fn run() -> Result<(), &'static str> {
    match cli::parse(std::env::args_os().skip(1))? {
        cli::Command::Help => {
            println!("{}", cli::HELP);
        }
        cli::Command::Version => {
            println!("nodecaliper {}", env!("CARGO_PKG_VERSION"));
        }
        cli::Command::Inspect { json } => {
            let snapshot = hardware::capture();
            output::inspect(&snapshot, json);
        }
        cli::Command::Evaluate {
            source,
            overhead_mib,
            reserve_mib,
            json,
        } => {
            let bytes = match source {
                cli::ModelSource::Bytes(bytes) => bytes,
                cli::ModelSource::File(path) => {
                    let metadata = std::fs::metadata(path)
                        .map_err(|_| "cannot inspect the selected model file")?;
                    if !metadata.is_file() || metadata.len() == 0 {
                        return Err("model file must be a nonempty regular file");
                    }
                    metadata.len()
                }
            };
            let snapshot = hardware::capture();
            let result = assessment::evaluate(
                bytes,
                overhead_mib,
                reserve_mib,
                snapshot
                    .memory
                    .as_ref()
                    .map(|memory| memory.available_bytes),
            )?;
            output::evaluation(&result, json);
        }
        cli::Command::CpuProbe { iterations, json } => {
            let result = probe::run(iterations);
            output::cpu_probe(&result, json);
        }
        cli::Command::ModelHeader { path, json } => {
            let parsed = model::inspect_file(&path)?;
            output::model_header(&parsed, json);
        }
        cli::Command::ModelSummary { path, json } => {
            let summary = model_metadata::summarize_file(&path)?;
            output::model_summary(&summary, json);
        }
        cli::Command::ModelValidate { path, json } => {
            let report = model_validate::validate_file(&path)?;
            output::model_validation(&report, json);
        }
        cli::Command::Benchmark {
            runtime,
            model,
            prompt_tokens,
            generation_tokens,
            repetitions,
            threads,
            gpu_layers,
            timeout_seconds,
            json,
        } => {
            let request = benchmark::Request {
                runtime,
                model,
                prompt_tokens,
                generation_tokens,
                repetitions,
                threads,
                gpu_layers,
                timeout_seconds,
            };
            let snapshot = hardware::capture();
            let available_memory = snapshot
                .memory
                .as_ref()
                .map(|memory| memory.available_bytes);
            let available_commit = snapshot
                .memory
                .as_ref()
                .and_then(|memory| memory.available_commit_bytes);
            let report = benchmark_process::run(&request, available_memory, available_commit)?;
            output::benchmark(&report, &snapshot.gpu_inventory, json);
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("nodecaliper: {message}");
            eprintln!("Run 'nodecaliper help' for usage.");
            ExitCode::from(2)
        }
    }
}
