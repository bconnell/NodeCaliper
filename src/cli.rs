// SPDX-License-Identifier: MPL-2.0

use std::ffi::OsString;
use std::path::PathBuf;

pub const HELP: &str = "\
NodeCaliper: measure local hardware and estimate a model's memory budget

Usage:
  nodecaliper inspect [--json]
  nodecaliper evaluate (--model-bytes BYTES | --model-file PATH)
      [--overhead-mib MIB] [--reserve-mib MIB] [--json]
  nodecaliper cpu-probe [--iterations COUNT] [--json]
  nodecaliper model-header --file PATH [--json]
  nodecaliper model-summary --file PATH [--json]
  nodecaliper help
  nodecaliper --version

Inspect reads local OS hardware information; no model is loaded.
Evaluate is a size-based estimate, NOT a verified inference compatibility test.
Defaults: 512 MiB overhead and 1024 MiB reserved memory.
cpu-probe is a bounded integer microbenchmark, NOT an AI inference benchmark.
model-header reads only a fixed-size GGUF header, not model weights or metadata.
model-summary scans a bounded GGUF metadata prefix and may return partial results.
No network requests, inference runtimes, or telemetry are built into this version.";

const DEFAULT_OVERHEAD_MIB: u64 = 512;
const DEFAULT_RESERVE_MIB: u64 = 1024;
const MAX_MIB: u64 = 1_048_576;
const MAX_PROBE_ITERATIONS: u64 = 5_000_000;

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
        "inspect" | "evaluate" | "cpu-probe" | "model-header" | "model-summary"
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
            "--file"
                if (verb == "model-header" || verb == "model-summary")
                    && model_header_path.is_none() =>
            {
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
