// SPDX-License-Identifier: MPL-2.0

use serde_json::{Map, Value};

pub const MAX_RUNTIME_OUTPUT_BYTES: usize = 1_048_576;

#[derive(Debug)]
pub struct Request {
    pub runtime: std::path::PathBuf,
    pub model: std::path::PathBuf,
    pub prompt_tokens: u64,
    pub generation_tokens: u64,
    pub repetitions: u64,
    pub threads: u64,
    pub gpu_layers: u64,
    pub timeout_seconds: u64,
}

#[derive(Debug, PartialEq)]
pub struct CaseMetrics {
    pub avg_ns: u64,
    pub stddev_ns: u64,
    pub avg_tokens_per_second: f64,
    pub stddev_tokens_per_second: f64,
    pub samples_ns: Vec<u64>,
    pub samples_tokens_per_second: Vec<f64>,
}

#[derive(Debug, PartialEq)]
pub struct Metrics {
    pub build_commit: String,
    pub build_number: u64,
    pub prompt: CaseMetrics,
    pub generation: CaseMetrics,
}

#[derive(Debug)]
pub struct ResultReport {
    pub model_bytes: u64,
    pub prompt_tokens: u64,
    pub generation_tokens: u64,
    pub repetitions: u64,
    pub threads: u64,
    pub requested_gpu_layers: u64,
    pub timeout_seconds: u64,
    pub preflight_required_bytes: u64,
    pub preflight_available_bytes: u64,
    pub runtime_build_commit: String,
    pub runtime_build_number: u64,
    pub prompt: CaseMetrics,
    pub generation: CaseMetrics,
    pub process_elapsed_millis: u64,
    pub process_peak_working_set_bytes: Option<u64>,
    pub working_set_source: &'static str,
}

fn required_u64(object: &Map<String, Value>, key: &'static str) -> Result<u64, &'static str> {
    object
        .get(key)
        .and_then(Value::as_u64)
        .ok_or("runtime output is missing a valid numeric field")
}

fn required_f64(object: &Map<String, Value>, key: &'static str) -> Result<f64, &'static str> {
    object
        .get(key)
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
        .ok_or("runtime output is missing a valid numeric field")
}

fn required_array<'a>(
    object: &'a Map<String, Value>,
    key: &'static str,
) -> Result<&'a [Value], &'static str> {
    object
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or("runtime output is missing a valid sample array")
}

fn parse_samples_u64(values: &[Value], repetitions: u64) -> Result<Vec<u64>, &'static str> {
    if values.len() != usize::try_from(repetitions).map_err(|_| "invalid repetition count")? {
        return Err("runtime output has an unexpected sample count");
    }
    let mut samples = Vec::with_capacity(values.len());
    for value in values {
        let sample = value
            .as_u64()
            .filter(|sample| *sample > 0)
            .ok_or("runtime output has an invalid timing sample")?;
        samples.push(sample);
    }
    Ok(samples)
}

fn parse_samples_f64(values: &[Value], repetitions: u64) -> Result<Vec<f64>, &'static str> {
    if values.len() != usize::try_from(repetitions).map_err(|_| "invalid repetition count")? {
        return Err("runtime output has an unexpected sample count");
    }
    let mut samples = Vec::with_capacity(values.len());
    for value in values {
        let sample = value
            .as_f64()
            .filter(|sample| sample.is_finite() && *sample > 0.0)
            .ok_or("runtime output has an invalid throughput sample")?;
        samples.push(sample);
    }
    Ok(samples)
}

fn parse_case(
    object: &Map<String, Value>,
    request: &Request,
    expected_prompt: u64,
    expected_generation: u64,
) -> Result<CaseMetrics, &'static str> {
    if required_u64(object, "n_prompt")? != expected_prompt
        || required_u64(object, "n_gen")? != expected_generation
    {
        return Err("runtime output has mismatched benchmark dimensions");
    }
    let gpu_layers = object
        .get("n_gpu_layers")
        .and_then(Value::as_i64)
        .ok_or("runtime output is missing GPU layer provenance")?;
    if gpu_layers != i64::try_from(request.gpu_layers).map_err(|_| "invalid GPU layer count")? {
        return Err("runtime output has mismatched GPU layer provenance");
    }

    let avg_ns = required_u64(object, "avg_ns")?;
    let stddev_ns = required_u64(object, "stddev_ns")?;
    let avg_tokens_per_second = required_f64(object, "avg_ts")?;
    let stddev_tokens_per_second = required_f64(object, "stddev_ts")?;
    if avg_ns == 0 || avg_tokens_per_second <= 0.0 || stddev_tokens_per_second < 0.0 {
        return Err("runtime output contains invalid benchmark measurements");
    }

    let samples_ns = parse_samples_u64(required_array(object, "samples_ns")?, request.repetitions)?;
    let samples_tokens_per_second =
        parse_samples_f64(required_array(object, "samples_ts")?, request.repetitions)?;

    Ok(CaseMetrics {
        avg_ns,
        stddev_ns,
        avg_tokens_per_second,
        stddev_tokens_per_second,
        samples_ns,
        samples_tokens_per_second,
    })
}

pub fn parse_llama_bench_json(bytes: &[u8], request: &Request) -> Result<Metrics, &'static str> {
    if bytes.len() > MAX_RUNTIME_OUTPUT_BYTES {
        return Err("runtime output exceeded the supported bound");
    }
    let value: Value =
        serde_json::from_slice(bytes).map_err(|_| "runtime output is invalid JSON")?;
    let rows = value
        .as_array()
        .filter(|rows| rows.len() == 2)
        .ok_or("runtime output must contain exactly two benchmark rows")?;

    let mut build_commit: Option<String> = None;
    let mut build_number: Option<u64> = None;
    let mut prompt = None;
    let mut generation = None;

    for row in rows {
        let object = row
            .as_object()
            .ok_or("runtime output contains an invalid benchmark row")?;
        let commit = object
            .get("build_commit")
            .and_then(Value::as_str)
            .filter(|commit| {
                (7..=40).contains(&commit.len())
                    && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
            .ok_or("runtime build provenance is unavailable")?
            .to_ascii_lowercase();
        let number = required_u64(object, "build_number")?;
        if build_commit.as_ref().is_some_and(|prior| prior != &commit)
            || build_number.is_some_and(|prior| prior != number)
        {
            return Err("runtime output mixes build provenance");
        }
        build_commit = Some(commit);
        build_number = Some(number);

        let n_prompt = required_u64(object, "n_prompt")?;
        let n_generation = required_u64(object, "n_gen")?;
        if n_prompt == request.prompt_tokens && n_generation == 0 {
            if prompt.is_some() {
                return Err("runtime output duplicates a benchmark row");
            }
            prompt = Some(parse_case(object, request, request.prompt_tokens, 0)?);
        } else if n_prompt == 0 && n_generation == request.generation_tokens {
            if generation.is_some() {
                return Err("runtime output duplicates a benchmark row");
            }
            generation = Some(parse_case(object, request, 0, request.generation_tokens)?);
        } else {
            return Err("runtime output has unexpected benchmark dimensions");
        }
    }

    Ok(Metrics {
        build_commit: build_commit.ok_or("runtime build provenance is unavailable")?,
        build_number: build_number.ok_or("runtime build provenance is unavailable")?,
        prompt: prompt.ok_or("runtime output is missing prompt measurements")?,
        generation: generation.ok_or("runtime output is missing generation measurements")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn request() -> Request {
        Request {
            runtime: PathBuf::from("PRIVATE_RUNTIME_PATH"),
            model: PathBuf::from("PRIVATE_MODEL_PATH"),
            prompt_tokens: 64,
            generation_tokens: 32,
            repetitions: 2,
            threads: 1,
            gpu_layers: 0,
            timeout_seconds: 120,
        }
    }

    fn row(prompt_tokens: u64, generation_tokens: u64) -> String {
        format!(
            r#"{{"build_commit":"deadbeef","build_number":123,"model_filename":"PRIVATE_MODEL_PATH","cpu_info":"PRIVATE_CPU_STRING","gpu_info":"PRIVATE_GPU_STRING","n_prompt":{prompt_tokens},"n_gen":{generation_tokens},"n_gpu_layers":0,"avg_ns":1000000,"stddev_ns":1000,"avg_ts":50.0,"stddev_ts":0.5,"samples_ns":[990000,1010000],"samples_ts":[50.5,49.5]}}"#
        )
    }

    fn valid_document() -> String {
        format!(
            "[{},{}]",
            row(64, 0),
            row(0, 32).replace("1000000", "2000000")
        )
    }

    #[test]
    fn parses_bounded_prompt_and_generation_rows_without_retaining_raw_strings() {
        let parsed = parse_llama_bench_json(valid_document().as_bytes(), &request())
            .expect("valid llama-bench JSON should parse");

        assert_eq!(parsed.build_commit.as_str(), "deadbeef");
        assert_eq!(parsed.prompt.avg_ns, 1_000_000);
        assert_eq!(parsed.generation.avg_ns, 2_000_000);
        assert_eq!(
            parsed.generation.samples_tokens_per_second.as_slice(),
            &[50.5, 49.5]
        );
        let debug = format!("{parsed:?}");
        assert!(!debug.contains("PRIVATE_MODEL_PATH"));
        assert!(!debug.contains("PRIVATE_RUNTIME_PATH"));
        assert!(!debug.contains("PRIVATE_CPU_STRING"));
        assert!(!debug.contains("PRIVATE_GPU_STRING"));
    }

    #[test]
    fn rejects_missing_duplicate_or_mismatched_measurement_rows() {
        let prompt = row(64, 0);
        let generation = row(0, 32);
        assert!(parse_llama_bench_json(prompt.as_bytes(), &request()).is_err());
        assert!(parse_llama_bench_json(
            format!("[{prompt},{prompt},{generation}]").as_bytes(),
            &request()
        )
        .is_err());
        assert!(parse_llama_bench_json(
            format!("[{},{}]", row(65, 0), generation).as_bytes(),
            &request()
        )
        .is_err());
        assert!(parse_llama_bench_json(
            format!("[{},{}]", prompt, row(0, 31)).as_bytes(),
            &request()
        )
        .is_err());
    }

    #[test]
    fn rejects_malformed_oversized_non_finite_or_incomplete_json() {
        assert!(parse_llama_bench_json(b"{", &request()).is_err());
        assert!(parse_llama_bench_json(&vec![b' '; 1_048_577], &request()).is_err());
        assert!(parse_llama_bench_json(
            valid_document().replace("50.0", "1e999").as_bytes(),
            &request()
        )
        .is_err());
        assert!(parse_llama_bench_json(
            valid_document()
                .replace("[990000,1010000]", "[990000]")
                .as_bytes(),
            &request()
        )
        .is_err());
        assert!(parse_llama_bench_json(
            valid_document()
                .replace("deadbeef", "../private/path")
                .as_bytes(),
            &request()
        )
        .is_err());
    }
}
