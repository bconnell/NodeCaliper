// SPDX-License-Identifier: MPL-2.0

use serde::de::{self, Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::{Map, Value};
use std::fmt;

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
    pub preflight_commit_available_bytes: u64,
    pub preflight_disk_required_bytes: u64,
    pub preflight_disk_available_bytes: u64,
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

fn sample_standard_deviation(samples: &[f64]) -> f64 {
    if samples.len() <= 1 {
        return 0.0;
    }

    let mut mean = 0.0;
    let mut squared_deviations = 0.0;
    for (index, sample) in samples.iter().enumerate() {
        let count = (index + 1) as f64;
        let delta = sample - mean;
        mean += delta / count;
        squared_deviations += delta * (sample - mean);
    }
    (squared_deviations / (samples.len() - 1) as f64).sqrt()
}

fn sample_standard_deviation_ns(samples: &[u64]) -> u64 {
    if samples.len() <= 1 {
        return 0;
    }

    let origin = i128::from(samples[0]);
    let mut mean = 0.0;
    let mut squared_deviations = 0.0;
    for (index, sample) in samples.iter().enumerate() {
        let value = (i128::from(*sample) - origin) as f64;
        let count = (index + 1) as f64;
        let delta = value - mean;
        mean += delta / count;
        squared_deviations += delta * (value - mean);
    }

    (squared_deviations / (samples.len() - 1) as f64)
        .sqrt()
        .trunc() as u64
}

fn runtime_standard_deviation_ns(samples: &[u64]) -> Option<u64> {
    if samples.len() <= 1 {
        return Some(0);
    }

    let count = u64::try_from(samples.len()).ok()?;
    let divisor = count - 1;
    let total = samples
        .iter()
        .try_fold(0_u64, |sum, sample| sum.checked_add(*sample))?;
    let mean = total / count;
    let squared_sum = samples.iter().try_fold(0_u64, |sum, sample| {
        sum.checked_add(sample.checked_mul(*sample)?)
    })?;
    let mean_squared_times_count = mean.checked_mul(mean)?.checked_mul(count)?;
    let variance = (squared_sum / divisor).checked_sub(mean_squared_times_count / divisor)?;

    // Mirror llama-bench's uint64 expression only when its intermediates are safe.
    Some((variance as f64).sqrt() as u64)
}

fn matches_reported_sample_throughput(reported: f64, calculated: f64) -> bool {
    (reported - calculated).abs() <= 0.0051
}

fn matches_reported_summary_throughput(reported: f64, calculated: f64) -> bool {
    (reported - calculated).abs() <= 0.000001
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
    // Some older retained results omit this field. If the runtime reports it,
    // conflicting thread provenance is invalid; otherwise the request remains
    // a requested setting, not measured actual thread use.
    if let Some(threads) = object.get("n_threads") {
        if threads.as_u64() != Some(request.threads) {
            return Err("runtime output has mismatched thread provenance");
        }
    }
    let gpu_layers = object
        .get("n_gpu_layers")
        .and_then(Value::as_i64)
        .ok_or("runtime output is missing GPU layer provenance")?;
    if gpu_layers != i64::try_from(request.gpu_layers).map_err(|_| "invalid GPU layer count")? {
        return Err("runtime output has mismatched GPU layer provenance");
    }

    let avg_ns = required_u64(object, "avg_ns")?;
    let reported_stddev_ns = required_u64(object, "stddev_ns")?;
    let avg_tokens_per_second = required_f64(object, "avg_ts")?;
    let stddev_tokens_per_second = required_f64(object, "stddev_ts")?;
    if avg_ns == 0 || avg_tokens_per_second <= 0.0 || stddev_tokens_per_second < 0.0 {
        return Err("runtime output contains invalid benchmark measurements");
    }

    let samples_ns = parse_samples_u64(required_array(object, "samples_ns")?, request.repetitions)?;
    let samples_tokens_per_second =
        parse_samples_f64(required_array(object, "samples_ts")?, request.repetitions)?;
    if samples_ns.is_empty() {
        return Err("runtime output has no timing samples");
    }

    let sample_count = u64::try_from(samples_ns.len()).map_err(|_| "invalid sample count")?;
    let total_sample_ns = samples_ns
        .iter()
        .try_fold(0_u64, |total, sample| total.checked_add(*sample));
    let calculated_avg_ns =
        total_sample_ns.ok_or("runtime output contains invalid timing samples")? / sample_count;
    if avg_ns != calculated_avg_ns {
        return Err("runtime output summary disagrees with its samples");
    }
    if let Some(calculated_runtime_stddev_ns) = runtime_standard_deviation_ns(&samples_ns) {
        if reported_stddev_ns.abs_diff(calculated_runtime_stddev_ns) > 1 {
            return Err("runtime output summary disagrees with its samples");
        }
    }
    let stddev_ns = sample_standard_deviation_ns(&samples_ns);

    let token_count = expected_prompt
        .checked_add(expected_generation)
        .filter(|count| *count > 0)
        .ok_or("runtime output has invalid benchmark dimensions")?;
    let calculated_sample_throughput = samples_ns
        .iter()
        .map(|sample_ns| 1_000_000_000.0 * token_count as f64 / *sample_ns as f64)
        .collect::<Vec<_>>();
    if samples_tokens_per_second
        .iter()
        .zip(&calculated_sample_throughput)
        .any(|(reported, calculated)| !matches_reported_sample_throughput(*reported, *calculated))
    {
        return Err("runtime output summary disagrees with its samples");
    }

    let calculated_avg_throughput =
        calculated_sample_throughput.iter().sum::<f64>() / sample_count as f64;
    let calculated_throughput_stddev = sample_standard_deviation(&calculated_sample_throughput);
    if !matches_reported_summary_throughput(avg_tokens_per_second, calculated_avg_throughput)
        || !matches_reported_summary_throughput(
            stddev_tokens_per_second,
            calculated_throughput_stddev,
        )
    {
        return Err("runtime output summary disagrees with its samples");
    }

    Ok(CaseMetrics {
        avg_ns,
        stddev_ns,
        avg_tokens_per_second,
        stddev_tokens_per_second,
        samples_ns,
        samples_tokens_per_second,
    })
}

// serde_json::Value alone silently accepts duplicate object keys. The runtime
// measurement row is an evidence contract, so ambiguous fields fail closed.
struct UniqueMeasurementRow(Map<String, Value>);

impl<'de> Deserialize<'de> for UniqueMeasurementRow {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RowVisitor;
        impl<'de> Visitor<'de> for RowVisitor {
            type Value = UniqueMeasurementRow;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a benchmark row with unique field names")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut fields: M) -> Result<Self::Value, M::Error> {
                let mut values = Map::new();
                while let Some((key, value)) = fields.next_entry::<String, Value>()? {
                    if values.insert(key, value).is_some() {
                        return Err(de::Error::custom("duplicate benchmark row field"));
                    }
                }
                Ok(UniqueMeasurementRow(values))
            }
        }
        deserializer.deserialize_map(RowVisitor)
    }
}

pub fn parse_llama_bench_json(bytes: &[u8], request: &Request) -> Result<Metrics, &'static str> {
    if bytes.len() > MAX_RUNTIME_OUTPUT_BYTES {
        return Err("runtime output exceeded the supported bound");
    }
    let rows: Vec<UniqueMeasurementRow> =
        serde_json::from_slice(bytes).map_err(|_| "runtime output is invalid or ambiguous JSON")?;
    if rows.len() != 2 {
        return Err("runtime output must contain exactly two benchmark rows");
    }

    let mut build_commit: Option<String> = None;
    let mut build_number: Option<u64> = None;
    let mut prompt = None;
    let mut generation = None;

    for row in &rows {
        let object = &row.0;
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
        row_with_samples(
            prompt_tokens,
            generation_tokens,
            [1_000_000_000, 2_000_000_000],
            707_106_781,
        )
    }

    fn row_with_samples(
        prompt_tokens: u64,
        generation_tokens: u64,
        samples_ns: [u64; 2],
        stddev_ns: u64,
    ) -> String {
        let token_count = (prompt_tokens + generation_tokens) as f64;
        let samples_ts = samples_ns.map(|sample| 1_000_000_000.0 * token_count / sample as f64);
        let average_ns = samples_ns.iter().sum::<u64>() / 2;
        let average_ts = (samples_ts[0] + samples_ts[1]) / 2.0;
        let stddev_ts = (samples_ts[0] - samples_ts[1]).abs() / 2.0_f64.sqrt();
        format!(
            r#"{{"build_commit":"deadbeef","build_number":123,"model_filename":"PRIVATE_MODEL_PATH","cpu_info":"PRIVATE_CPU_STRING","gpu_info":"PRIVATE_GPU_STRING","n_prompt":{prompt_tokens},"n_gen":{generation_tokens},"n_gpu_layers":0,"avg_ns":{average_ns},"stddev_ns":{stddev_ns},"avg_ts":{average_ts:.1},"stddev_ts":{stddev_ts:.6},"samples_ns":[{},{ }],"samples_ts":[{:.1},{:.1}]}}"#,
            samples_ns[0], samples_ns[1], samples_ts[0], samples_ts[1]
        )
    }

    fn valid_document() -> String {
        format!("[{},{}]", row(64, 0), row(0, 32))
    }

    #[test]
    fn parses_bounded_prompt_and_generation_rows_without_retaining_raw_strings() {
        let parsed = parse_llama_bench_json(valid_document().as_bytes(), &request())
            .expect("valid llama-bench JSON should parse");

        assert_eq!(parsed.build_commit.as_str(), "deadbeef");
        assert_eq!(parsed.prompt.avg_ns, 1_500_000_000);
        assert_eq!(parsed.generation.avg_ns, 1_500_000_000);
        assert_eq!(
            parsed.generation.samples_tokens_per_second.as_slice(),
            &[32.0, 16.0]
        );
        let debug = format!("{parsed:?}");
        assert!(!debug.contains("PRIVATE_MODEL_PATH"));
        assert!(!debug.contains("PRIVATE_RUNTIME_PATH"));
        assert!(!debug.contains("PRIVATE_CPU_STRING"));
        assert!(!debug.contains("PRIVATE_GPU_STRING"));
    }

    #[test]
    fn rejects_duplicate_json_measurement_keys_instead_of_last_value_wins() {
        let document = valid_document().replacen(
            r#""build_number":123"#,
            r#""build_number":999,"build_number":123"#,
            1,
        );
        assert!(parse_llama_bench_json(document.as_bytes(), &request()).is_err());
    }

    #[test]
    fn rejects_reported_threads_that_conflict_with_requested_threads() {
        let document =
            valid_document().replace(r#""n_gpu_layers":0"#, r#""n_threads":2,"n_gpu_layers":0"#);
        assert!(parse_llama_bench_json(document.as_bytes(), &request()).is_err());
        let document =
            valid_document().replace(r#""n_gpu_layers":0"#, r#""n_threads":1,"n_gpu_layers":0"#);
        assert!(parse_llama_bench_json(document.as_bytes(), &request()).is_ok());
    }

    #[test]
    fn accepts_published_llama_bench_timing_samples() {
        let mut request = request();
        request.prompt_tokens = 512;
        request.generation_tokens = 128;
        request.repetitions = 5;
        let document = r#"[
            {"build_commit":"8cf427ff","build_number":5163,"n_prompt":512,"n_gen":0,"n_gpu_layers":0,"avg_ns":72135640,"stddev_ns":1453752,"avg_ts":7100.002165,"stddev_ts":140.341520,"samples_ns":[74601900,71632900,71745200,71952700,70745500],"samples_ts":[6863.1,7147.55,7136.37,7115.79,7237.21]},
            {"build_commit":"8cf427ff","build_number":5163,"n_prompt":0,"n_gen":128,"n_gpu_layers":0,"avg_ns":1076767880,"stddev_ns":9449585,"avg_ts":118.881588,"stddev_ts":1.041811,"samples_ns":[1075361300,1065089400,1071761200,1081934900,1089692600],"samples_ts":[119.03,120.178,119.43,118.307,117.464]}
        ]"#;
        let parsed = parse_llama_bench_json(document.as_bytes(), &request)
            .expect("published llama-bench sample rows should parse");

        assert_eq!(parsed.prompt.avg_ns, 72_135_640);
        assert_eq!(parsed.prompt.stddev_ns, 1_453_752);
        assert_eq!(parsed.generation.avg_ns, 1_076_767_880);
        assert_eq!(parsed.generation.stddev_ns, 9_449_585);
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
    fn rejects_summary_statistics_that_conflict_with_run_samples() {
        let valid = valid_document();
        let inconsistent_average_duration =
            valid.replacen("\"avg_ns\":1500000000", "\"avg_ns\":1499999999", 1);
        assert!(
            parse_llama_bench_json(inconsistent_average_duration.as_bytes(), &request()).is_err()
        );

        let inconsistent_average_throughput =
            valid.replacen("\"avg_ts\":48.0", "\"avg_ts\":49.0", 1);
        assert!(
            parse_llama_bench_json(inconsistent_average_throughput.as_bytes(), &request()).is_err()
        );

        let slightly_inconsistent_average =
            valid.replacen("\"avg_ts\":48.0", "\"avg_ts\":48.005", 1);
        assert!(
            parse_llama_bench_json(slightly_inconsistent_average.as_bytes(), &request()).is_err()
        );

        let inconsistent_sample_throughput = valid.replacen(
            "\"samples_ts\":[64.0,32.0]",
            "\"samples_ts\":[64.0,31.0]",
            1,
        );
        assert!(inconsistent_sample_throughput.contains("\"samples_ts\":[64.0,31.0]"));
        assert!(
            parse_llama_bench_json(inconsistent_sample_throughput.as_bytes(), &request()).is_err()
        );

        let inconsistent_sample_deviation =
            valid.replacen("\"stddev_ts\":22.627417", "\"stddev_ts\":20.0", 1);
        assert!(
            parse_llama_bench_json(inconsistent_sample_deviation.as_bytes(), &request()).is_err()
        );

        let inconsistent_duration_deviation =
            valid.replacen("\"stddev_ns\":707106781", "\"stddev_ns\":0", 1);
        assert!(
            parse_llama_bench_json(inconsistent_duration_deviation.as_bytes(), &request()).is_err()
        );
    }

    #[test]
    fn recomputes_duration_deviation_when_runtime_integer_math_overflows() {
        let prompt = row_with_samples(64, 0, [5_000_000_000, 10_000_000_000], 0);
        let document = format!("[{prompt},{}]", row(0, 32));
        let parsed = parse_llama_bench_json(document.as_bytes(), &request())
            .expect("bounded samples should remain usable when runtime deviation overflows");

        assert_eq!(parsed.prompt.stddev_ns, 3_535_533_905);
    }

    #[test]
    fn recomputes_duration_deviation_when_runtime_integer_mean_loses_precision() {
        let prompt = row_with_samples(64, 0, [1_000_000_000, 1_000_000_001], 44_721);
        let document = format!("[{prompt},{}]", row(0, 32));
        let parsed = parse_llama_bench_json(document.as_bytes(), &request())
            .expect("valid samples should remain usable when runtime deviation is inaccurate");

        assert_eq!(parsed.prompt.stddev_ns, 0);
    }

    #[test]
    fn rejects_malformed_oversized_non_finite_or_incomplete_json() {
        assert!(parse_llama_bench_json(b"{", &request()).is_err());
        assert!(parse_llama_bench_json(&vec![b' '; 1_048_577], &request()).is_err());
        assert!(parse_llama_bench_json(
            valid_document()
                .replace("\"avg_ts\":48.0", "\"avg_ts\":1e999")
                .as_bytes(),
            &request()
        )
        .is_err());
        assert!(parse_llama_bench_json(
            valid_document()
                .replace(
                    "\"samples_ns\":[1000000000,2000000000]",
                    "\"samples_ns\":[1000000000]",
                )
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
