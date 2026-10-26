// SPDX-License-Identifier: MPL-2.0

use std::ffi::OsString;
use std::path::PathBuf;

pub const HELP: &str = "\
NodeCaliper: inspect local hardware, estimate memory and measure a selected benchmark

Usage:
  nodecaliper inspect [--json]
  nodecaliper evaluate (--model-bytes BYTES | --model-file PATH)
      [--overhead-mib MIB] [--reserve-mib MIB] [--json]
  nodecaliper cpu-probe [--iterations COUNT] [--json]
  nodecaliper model-header --file PATH [--json]
  nodecaliper model-summary --file PATH [--json]
  nodecaliper model-validate --file PATH [--json]
  nodecaliper benchmark --runtime PATH --model-file PATH
      [--prompt-tokens COUNT] [--generation-tokens COUNT] [--repetitions COUNT]
      [--threads COUNT] [--gpu-layers COUNT] [--timeout-seconds COUNT] [--json]
  nodecaliper help
  nodecaliper --version

Inspect reads local OS hardware information and bounded GPU inventory; no model is loaded.
GPU fields are source-qualified observations, not proof of runtime use or model fit.
Evaluate is a size-based estimate, NOT a verified inference compatibility test.
Defaults: 512 MiB overhead and 1024 MiB reserved memory.
cpu-probe is a bounded integer microbenchmark, NOT an AI inference benchmark.
model-header reads only a fixed-size GGUF header, not model weights or metadata.
model-summary scans a bounded GGUF metadata prefix and may return partial results.
model-validate checks bounded GGUF metadata and tensor-table structure; tensor payloads are not read.
benchmark explicitly runs one user-selected local llama-bench process and model.
Benchmark defaults are CPU-only, one thread, and 64 prompt / 32 generated tokens.
Limits: 1024 prompt, 256 generated, 5 repetitions, 64 threads, 256 GPU layers, 300 seconds.
GPU offload is opt-in; requested layers do not confirm GPU use or available GPU memory.
Its memory preflight is model size + 512 MiB overhead + 1024 MiB reserve, not a guarantee.
The selected runtime runs with your account permissions; no network audit is performed.
No runtime is installed, and no model is downloaded automatically.";

const DEFAULT_OVERHEAD_MIB: u64 = 512;
const DEFAULT_RESERVE_MIB: u64 = 1024;
const MAX_MIB: u64 = 1_048_576;
const MAX_PROBE_ITERATIONS: u64 = 5_000_000;
const DEFAULT_PROMPT_TOKENS: u64 = 64;
const DEFAULT_GENERATION_TOKENS: u64 = 32;
const DEFAULT_BENCHMARK_REPETITIONS: u64 = 1;
const DEFAULT_BENCHMARK_THREADS: u64 = 1;
const DEFAULT_BENCHMARK_GPU_LAYERS: u64 = 0;
const DEFAULT_BENCHMARK_TIMEOUT_SECONDS: u64 = 120;

#[derive(Debug)]
pub enum ModelSource {
    Bytes(u64),
    File(PathBuf),
}

#[derive(Debug)]
pub enum Command {
    Help,
    Version,
    Inspect {
        json: bool,
    },
    Evaluate {
        source: ModelSource,
        overhead_mib: u64,
        reserve_mib: u64,
        json: bool,
    },
    CpuProbe {
        iterations: u64,
        json: bool,
    },
    ModelHeader {
        path: PathBuf,
        json: bool,
    },
    ModelSummary {
        path: PathBuf,
        json: bool,
    },
    ModelValidate {
        path: PathBuf,
        json: bool,
    },
    Benchmark {
        runtime: PathBuf,
        model: PathBuf,
        prompt_tokens: u64,
        generation_tokens: u64,
        repetitions: u64,
        threads: u64,
        gpu_layers: u64,
        timeout_seconds: u64,
        json: bool,
    },
}

fn text(value: OsString) -> Result<String, &'static str> {
    value
        .into_string()
        .map_err(|_| "command arguments must use valid Unicode")
}

fn value(args: &mut impl Iterator<Item = OsString>) -> Result<String, &'static str> {
    text(args.next().ok_or("missing option value")?)
}

fn number(args: &mut impl Iterator<Item = OsString>) -> Result<u64, &'static str> {
    value(args)?
        .parse::<u64>()
        .map_err(|_| "option value must be a nonnegative decimal integer")
}

pub fn parse(args: impl Iterator<Item = OsString>) -> Result<Command, &'static str> {
    let mut args = args;
    let verb = match args.next() {
        Some(value) => text(value)?,
        None => return Ok(Command::Help),
    };
    if verb == "help" || verb == "--help" {
        return if args.next().is_none() {
            Ok(Command::Help)
        } else {
            Err("help does not accept options")
        };
    }
    if verb == "--version" {
        return if args.next().is_none() {
            Ok(Command::Version)
        } else {
            Err("--version does not accept options")
        };
    }
    if !matches!(
        verb.as_str(),
        "inspect"
            | "evaluate"
            | "cpu-probe"
            | "model-header"
            | "model-summary"
            | "model-validate"
            | "benchmark"
    ) {
        return Err("unknown command");
    }

    let mut json = false;
    let mut source = None;
    let mut overhead_mib = DEFAULT_OVERHEAD_MIB;
    let mut reserve_mib = DEFAULT_RESERVE_MIB;
    let mut seen_overhead = false;
    let mut seen_reserve = false;
    let mut iterations = 100_000u64;
    let mut seen_iterations = false;
    let mut model_header_path = None;
    let accepts_file = matches!(
        verb.as_str(),
        "model-header" | "model-summary" | "model-validate"
    );
    let mut benchmark_runtime = None;
    let mut benchmark_model = None;
    let mut prompt_tokens = DEFAULT_PROMPT_TOKENS;
    let mut generation_tokens = DEFAULT_GENERATION_TOKENS;
    let mut repetitions = DEFAULT_BENCHMARK_REPETITIONS;
    let mut threads = DEFAULT_BENCHMARK_THREADS;
    let mut gpu_layers = DEFAULT_BENCHMARK_GPU_LAYERS;
    let mut timeout_seconds = DEFAULT_BENCHMARK_TIMEOUT_SECONDS;
    let mut seen_prompt_tokens = false;
    let mut seen_generation_tokens = false;
    let mut seen_repetitions = false;
    let mut seen_threads = false;
    let mut seen_gpu_layers = false;
    let mut seen_timeout_seconds = false;

    while let Some(argument) = args.next() {
        let flag = text(argument)?;
        match flag.as_str() {
            "--json" if !json => json = true,
            "--model-bytes" if verb == "evaluate" && source.is_none() => {
                let bytes = number(&mut args)?;
                if bytes == 0 {
                    return Err("model size must be greater than zero");
                }
                source = Some(ModelSource::Bytes(bytes));
            }
            "--model-file" if verb == "evaluate" && source.is_none() => {
                let path = value(&mut args)?;
                if path.is_empty() {
                    return Err("model file path must not be empty");
                }
                source = Some(ModelSource::File(PathBuf::from(path)));
            }
            "--runtime" if verb == "benchmark" && benchmark_runtime.is_none() => {
                let path = value(&mut args)?;
                if path.is_empty() {
                    return Err("runtime path must not be empty");
                }
                benchmark_runtime = Some(PathBuf::from(path));
            }
            "--model-file" if verb == "benchmark" && benchmark_model.is_none() => {
                let path = value(&mut args)?;
                if path.is_empty() {
                    return Err("model file path must not be empty");
                }
                benchmark_model = Some(PathBuf::from(path));
            }
            "--overhead-mib" if verb == "evaluate" && !seen_overhead => {
                overhead_mib = number(&mut args)?;
                seen_overhead = true;
                if overhead_mib > MAX_MIB {
                    return Err("overhead exceeds the supported bound");
                }
            }
            "--reserve-mib" if verb == "evaluate" && !seen_reserve => {
                reserve_mib = number(&mut args)?;
                seen_reserve = true;
                if reserve_mib > MAX_MIB {
                    return Err("reserve exceeds the supported bound");
                }
            }
            "--file" if accepts_file && model_header_path.is_none() => {
                let path = value(&mut args)?;
                if path.is_empty() {
                    return Err("model header path must not be empty");
                }
                model_header_path = Some(PathBuf::from(path));
            }
            "--iterations" if verb == "cpu-probe" && !seen_iterations => {
                iterations = number(&mut args)?;
                seen_iterations = true;
                if !(1..=MAX_PROBE_ITERATIONS).contains(&iterations) {
                    return Err("iterations must be between 1 and 5000000");
                }
            }
            "--prompt-tokens" if verb == "benchmark" && !seen_prompt_tokens => {
                prompt_tokens = number(&mut args)?;
                seen_prompt_tokens = true;
                if !(1..=1024).contains(&prompt_tokens) {
                    return Err("prompt tokens must be between 1 and 1024");
                }
            }
            "--generation-tokens" if verb == "benchmark" && !seen_generation_tokens => {
                generation_tokens = number(&mut args)?;
                seen_generation_tokens = true;
                if !(1..=256).contains(&generation_tokens) {
                    return Err("generation tokens must be between 1 and 256");
                }
            }
            "--repetitions" if verb == "benchmark" && !seen_repetitions => {
                repetitions = number(&mut args)?;
                seen_repetitions = true;
                if !(1..=5).contains(&repetitions) {
                    return Err("repetitions must be between 1 and 5");
                }
            }
            "--threads" if verb == "benchmark" && !seen_threads => {
                threads = number(&mut args)?;
                seen_threads = true;
                if !(1..=64).contains(&threads) {
                    return Err("threads must be between 1 and 64");
                }
            }
            "--gpu-layers" if verb == "benchmark" && !seen_gpu_layers => {
                gpu_layers = number(&mut args)?;
                seen_gpu_layers = true;
                if gpu_layers > 256 {
                    return Err("GPU layers must be between 0 and 256");
                }
            }
            "--timeout-seconds" if verb == "benchmark" && !seen_timeout_seconds => {
                timeout_seconds = number(&mut args)?;
                seen_timeout_seconds = true;
                if !(1..=300).contains(&timeout_seconds) {
                    return Err("timeout must be between 1 and 300 seconds");
                }
            }
            _ => return Err("unknown, duplicate, or unsupported option"),
        }
    }

    match verb.as_str() {
        "inspect" => Ok(Command::Inspect { json }),
        "evaluate" => Ok(Command::Evaluate {
            source: source.ok_or("evaluate requires exactly one model size source")?,
            overhead_mib,
            reserve_mib,
            json,
        }),
        "cpu-probe" => Ok(Command::CpuProbe { iterations, json }),
        "model-header" => Ok(Command::ModelHeader {
            path: model_header_path.ok_or("model-header requires --file PATH")?,
            json,
        }),
        "model-summary" => Ok(Command::ModelSummary {
            path: model_header_path.ok_or("model-summary requires --file PATH")?,
            json,
        }),
        "model-validate" => Ok(Command::ModelValidate {
            path: model_header_path.ok_or("model-validate requires --file PATH")?,
            json,
        }),
        "benchmark" => Ok(Command::Benchmark {
            runtime: benchmark_runtime.ok_or("benchmark requires --runtime PATH")?,
            model: benchmark_model.ok_or("benchmark requires --model-file PATH")?,
            prompt_tokens,
            generation_tokens,
            repetitions,
            threads,
            gpu_layers,
            timeout_seconds,
            json,
        }),
        _ => Err("unknown command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_words(words: &[&str]) -> Result<Command, &'static str> {
        parse(words.iter().map(|word| OsString::from(*word)))
    }

    #[test]
    fn no_arguments_prints_help() {
        assert!(matches!(parse_words(&[]), Ok(Command::Help)));
    }

    #[test]
    fn requires_exactly_one_source() {
        assert!(parse_words(&["evaluate"]).is_err());
        assert!(parse_words(&["evaluate", "--model-bytes", "1", "--model-file", "x"]).is_err());
        assert!(parse_words(&["evaluate", "--model-bytes", "0"]).is_err());
    }

    #[test]
    fn rejects_unbounded_or_ambiguous_options() {
        assert!(parse_words(&["cpu-probe", "--iterations", "5000001"]).is_err());
        assert!(parse_words(&["cpu-probe", "--iterations", "0"]).is_err());
        assert!(parse_words(&["inspect", "--json", "--json"]).is_err());
        assert!(
            parse_words(&["evaluate", "--model-bytes", "1", "--reserve-mib", "1048577"]).is_err()
        );
        assert!(parse_words(&["inspect", "--model-bytes", "1"]).is_err());
        assert!(parse_words(&["evaluate", "--model-bytes", "-1"]).is_err());
    }

    #[test]
    fn model_header_requires_one_explicit_file() {
        assert!(parse_words(&["model-header"]).is_err());
        assert!(parse_words(&["model-header", "--file", "a", "--file", "b"]).is_err());
        assert!(parse_words(&["model-header", "--file", "a", "--model-bytes", "1"]).is_err());
        assert!(matches!(
            parse_words(&["model-header", "--file", "sample.gguf", "--json"]),
            Ok(Command::ModelHeader { json: true, .. })
        ));
    }

    #[test]
    fn summary_requires_one_explicit_file() {
        assert!(parse_words(&["model-summary"]).is_err());
        assert!(parse_words(&["model-summary", "--file", "a", "--file", "b"]).is_err());
        assert!(matches!(
            parse_words(&["model-summary", "--file", "sample.gguf", "--json"]),
            Ok(Command::ModelSummary { json: true, .. })
        ));
    }

    #[test]
    fn structural_validation_requires_one_explicit_file() {
        assert!(parse_words(&["model-validate"]).is_err());
        assert!(parse_words(&["model-validate", "--file", "a", "--file", "b"]).is_err());
        assert!(matches!(
            parse_words(&["model-validate", "--file", "sample.gguf", "--json"]),
            Ok(Command::ModelValidate { json: true, .. })
        ));
    }

    #[test]
    fn benchmark_accepts_explicit_local_paths_with_safe_defaults() {
        match parse_words(&[
            "benchmark",
            "--runtime",
            "llama-bench.exe",
            "--model-file",
            "model.gguf",
            "--json",
        ]) {
            Ok(Command::Benchmark {
                runtime,
                model,
                prompt_tokens: 64,
                generation_tokens: 32,
                repetitions: 1,
                threads: 1,
                gpu_layers: 0,
                timeout_seconds: 120,
                json: true,
            }) if runtime.as_path() == std::path::Path::new("llama-bench.exe")
                && model.as_path() == std::path::Path::new("model.gguf") => {}
            _ => panic!("unexpected benchmark defaults"),
        }
    }

    #[test]
    fn benchmark_accepts_documented_maximum_bounds() {
        match parse_words(&[
            "benchmark",
            "--runtime",
            "llama-bench.exe",
            "--model-file",
            "model.gguf",
            "--prompt-tokens",
            "1024",
            "--generation-tokens",
            "256",
            "--repetitions",
            "5",
            "--threads",
            "64",
            "--gpu-layers",
            "256",
            "--timeout-seconds",
            "300",
        ]) {
            Ok(Command::Benchmark {
                prompt_tokens: 1024,
                generation_tokens: 256,
                repetitions: 5,
                threads: 64,
                gpu_layers: 256,
                timeout_seconds: 300,
                ..
            }) => {}
            _ => panic!("documented benchmark bounds were not preserved"),
        }
    }

    #[test]
    fn benchmark_requires_one_runtime_and_model_and_rejects_bad_controls() {
        assert!(parse_words(&["benchmark", "--model-file", "model.gguf"]).is_err());
        assert!(parse_words(&["benchmark", "--runtime", "llama-bench.exe"]).is_err());
        assert!(parse_words(&[
            "benchmark",
            "--runtime",
            "a",
            "--runtime",
            "b",
            "--model-file",
            "model.gguf",
        ])
        .is_err());
        assert!(parse_words(&[
            "benchmark",
            "--runtime",
            "a",
            "--model-file",
            "model.gguf",
            "--model-file",
            "other.gguf",
        ])
        .is_err());
        for (option, value) in [
            ("--prompt-tokens", "0"),
            ("--prompt-tokens", "1025"),
            ("--generation-tokens", "0"),
            ("--generation-tokens", "257"),
            ("--repetitions", "0"),
            ("--repetitions", "6"),
            ("--threads", "0"),
            ("--threads", "65"),
            ("--gpu-layers", "257"),
            ("--timeout-seconds", "0"),
            ("--timeout-seconds", "301"),
        ] {
            assert!(
                parse_words(&[
                    "benchmark",
                    "--runtime",
                    "a",
                    "--model-file",
                    "model.gguf",
                    option,
                    value,
                ])
                .is_err(),
                "accepted {option}={value}"
            );
        }
        assert!(parse_words(&[
            "benchmark",
            "--runtime",
            "a",
            "--model-file",
            "model.gguf",
            "--prompt-tokens",
            "64",
            "--prompt-tokens",
            "64",
        ])
        .is_err());
        assert!(parse_words(&[
            "benchmark",
            "--runtime",
            "a",
            "--model-file",
            "model.gguf",
            "--model-bytes",
            "1",
        ])
        .is_err());
    }

    #[test]
    fn accepted_options_are_preserved() {
        let parsed = parse_words(&[
            "evaluate",
            "--model-bytes",
            "1073741824",
            "--reserve-mib",
            "2048",
            "--overhead-mib",
            "64",
            "--json",
        ]);
        match parsed {
            Ok(Command::Evaluate {
                source: ModelSource::Bytes(1_073_741_824),
                overhead_mib: 64,
                reserve_mib: 2048,
                json: true,
            }) => {}
            _ => panic!("unexpected parsed command"),
        }
    }
}
