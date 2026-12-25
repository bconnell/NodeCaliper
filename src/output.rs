// SPDX-License-Identifier: MPL-2.0

use crate::assessment::Evaluation;
use crate::benchmark::{CaseMetrics, ResultReport};
use crate::gpu_inventory::Inventory;
use crate::hardware::Snapshot;
use crate::model::ModelHeader;
use crate::model_metadata::Summary;
use crate::probe::Probe;

fn optional_number(value: Option<u64>) -> String {
    value.map_or_else(|| "null".to_owned(), |number| number.to_string())
}

pub fn inspect_json(snapshot: &Snapshot) -> String {
    let memory_total = snapshot.memory.as_ref().map(|memory| memory.total_bytes);
    let memory_available = snapshot
        .memory
        .as_ref()
        .map(|memory| memory.available_bytes);
    let source = match (snapshot.os, snapshot.memory.is_some()) {
        ("linux", true) => "linux_proc_meminfo",
        ("windows", true) => "windows_global_memory_status",
        _ => "unavailable",
    };
    let gpu_inventory = snapshot.gpu_inventory.to_json().to_string();
    format!(
        r#"{{"schema_version":1,"kind":"hardware_snapshot","os":"{}","architecture":"{}","logical_processors":{},"memory_total_bytes":{},"memory_available_bytes":{},"memory_source":"{}","gpu_inventory":{},"claims":{{"model_gpu_fit_verified":false,"runtime_gpu_allocation_measured":false}}}}"#,
        snapshot.os,
        snapshot.architecture,
        optional_number(snapshot.logical_processors),
        optional_number(memory_total),
        optional_number(memory_available),
        source,
        gpu_inventory
    )
}

pub fn inspect(snapshot: &Snapshot, json: bool) {
    if json {
        println!("{}", inspect_json(snapshot));
        return;
    }
    println!("NodeCaliper hardware snapshot");
    println!("OS: {} ({})", snapshot.os, snapshot.architecture);
    println!(
        "Logical processors: {}",
        optional_number(snapshot.logical_processors)
    );
    match &snapshot.memory {
        Some(memory) => {
            println!("Physical RAM: {} bytes", memory.total_bytes);
            println!(
                "OS available physical RAM: {} bytes",
                memory.available_bytes
            );
        }
        None => println!("Physical memory information: unavailable"),
    }
    print_gpu_inventory(&snapshot.gpu_inventory);
    println!("Model GPU fit verified: no; runtime GPU allocation measured: no");
}

fn print_gpu_inventory(inventory: &Inventory) {
    println!(
        "GPU inventory: {} via {} ({} adapter(s))",
        inventory.status.as_str(),
        inventory.source,
        inventory.adapters.len()
    );
    for (index, adapter) in inventory.adapters.iter().enumerate() {
        println!(
            "GPU adapter {}: {} (vendor {}, device {})",
            index + 1,
            adapter.name.as_deref().unwrap_or("unknown"),
            adapter
                .vendor_id
                .map_or_else(|| "unknown".to_owned(), |value| format!("0x{value:04x}")),
            adapter
                .device_id
                .map_or_else(|| "unknown".to_owned(), |value| format!("0x{value:04x}"))
        );
        for observation in &adapter.memory_observations {
            println!(
                "  {}: {} bytes ({}, {})",
                observation.kind,
                optional_number(observation.bytes),
                observation.source,
                observation.scope
            );
        }
    }
}

pub fn evaluation_json(value: &Evaluation) -> String {
    format!(
        r#"{{"schema_version":1,"kind":"memory_budget_estimate","model_bytes":{},"overhead_bytes":{},"reserve_bytes":{},"required_bytes":{},"available_bytes":{},"status":"{}","inference_verified":false}}"#,
        value.model_bytes,
        value.overhead_bytes,
        value.reserve_bytes,
        value.required_bytes,
        optional_number(value.available_bytes),
        value.status.as_str()
    )
}

pub fn evaluation(value: &Evaluation, json: bool) {
    if json {
        println!("{}", evaluation_json(value));
        return;
    }
    println!("NodeCaliper estimated memory budget");
    println!("Model size supplied: {} bytes", value.model_bytes);
    println!("Configured overhead: {} bytes", value.overhead_bytes);
    println!("Reserved headroom: {} bytes", value.reserve_bytes);
    println!(
        "Estimated memory requirement: {} bytes",
        value.required_bytes
    );
    println!(
        "OS available physical memory: {}",
        optional_number(value.available_bytes)
    );
    println!("Budget status: {}", value.status.as_str());
    println!("This estimate does not verify that a model can run.");
}

pub fn model_header_json(value: &ModelHeader) -> String {
    format!(
        r#"{{"schema_version":1,"kind":"model_header","format":"{}","format_version":{},"tensor_count":{},"metadata_entry_count":{},"parsed_header_bytes":{},"contents_validated":{}}}"#,
        value.format,
        value.version,
        value.tensor_count,
        value.metadata_entry_count,
        value.parsed_header_bytes,
        value.contents_validated
    )
}

pub fn model_header(value: &ModelHeader, json: bool) {
    if json {
        println!("{}", model_header_json(value));
        return;
    }
    println!("NodeCaliper model header (contents not validated)");
    println!("Format: {}", value.format);
    println!("Format version: {}", value.version);
    println!("Declared tensors: {}", value.tensor_count);
    println!("Declared metadata entries: {}", value.metadata_entry_count);
    println!(
        "Read: {} header bytes; no weights or metadata parsed",
        value.parsed_header_bytes
    );
    println!("This header read does not verify model integrity or compatibility.");
}

pub fn model_summary_json(value: &Summary) -> String {
    let architecture = match &value.architecture {
        Some(architecture) => format!(r#""{}""#, architecture),
        None => "null".to_owned(),
    };
    format!(
        r#"{{"schema_version":1,"kind":"model_metadata_summary","format":"gguf","format_version":{},"architecture":{},"file_type":{},"metadata_entries_declared":{},"metadata_entries_scanned":{},"metadata_scan_complete":{},"metadata_bytes_traversed":{},"contents_validated":false}}"#,
        value.header.version,
        architecture,
        optional_number(value.file_type.map(u64::from)),
        value.header.metadata_entry_count,
        value.metadata_entries_scanned,
        value.metadata_scan_complete,
        value.metadata_bytes_traversed
    )
}

pub fn model_summary(value: &Summary, json: bool) {
    if json {
        println!("{}", model_summary_json(value));
        return;
    }
    println!("NodeCaliper bounded GGUF metadata summary");
    println!(
        "Architecture: {}",
        value.architecture.as_deref().unwrap_or("unavailable")
    );
    println!(
        "File type: {}",
        optional_number(value.file_type.map(u64::from))
    );
    println!("Entries scanned: {}", value.metadata_entries_scanned);
    println!("Metadata scan complete: {}", value.metadata_scan_complete);
    println!("Model contents and inference compatibility were NOT validated.");
}

pub fn model_validation_json(value: &crate::model_validate::ValidationReport) -> String {
    format!(
        r#"{{"schema_version":1,"kind":"gguf_structure_validation","format":"gguf","format_version":{},"metadata_entries_declared":{},"metadata_entries_scanned":{},"metadata_scan_complete":true,"metadata_bytes_traversed":{},"tensor_count_declared":{},"tensor_entries_scanned":{},"tensor_table_complete":true,"alignment_bytes":{},"tensor_data_offset_bytes":{},"maximum_tensor_end_offset_bytes":{},"tensor_payloads_read":false,"structure_validated":true,"contents_validated":false,"runtime_compatibility_verified":false}}"#,
        value.header.version,
        value.header.metadata_entry_count,
        value.metadata_entries_scanned,
        value.metadata_bytes_traversed,
        value.header.tensor_count,
        value.tensor_entries_scanned,
        value.alignment_bytes,
        value.tensor_data_offset_bytes,
        value.maximum_tensor_end_offset_bytes
    )
}

pub fn model_validation(value: &crate::model_validate::ValidationReport, json: bool) {
    if json {
        println!("{}", model_validation_json(value));
        return;
    }
    println!("NodeCaliper GGUF structure validation");
    println!(
        "Metadata entries checked: {}",
        value.metadata_entries_scanned
    );
    println!("Tensor entries checked: {}", value.tensor_entries_scanned);
    println!("Tensor alignment: {} bytes", value.alignment_bytes);
    println!(
        "Tensor data starts at byte {}",
        value.tensor_data_offset_bytes
    );
    println!("Tensor table and referenced extents are structurally consistent.");
    println!("Tensor payload bytes were not read or verified.");
    println!("Model integrity and runtime compatibility were NOT validated.");
}

pub fn cpu_probe_json(value: &Probe) -> String {
    format!(
        r#"{{"schema_version":1,"kind":"cpu_integer_probe","iterations":{},"elapsed_nanoseconds":{},"checksum":{},"checksum_hex":"{:016x}","inference_benchmark":false}}"#,
        value.iterations, value.elapsed_nanos, value.checksum, value.checksum
    )
}

pub fn cpu_probe(value: &Probe, json: bool) {
    if json {
        println!("{}", cpu_probe_json(value));
        return;
    }
    println!("NodeCaliper CPU integer probe (not an inference benchmark)");
    println!("Iterations: {}", value.iterations);
    println!("Elapsed nanoseconds: {}", value.elapsed_nanos);
    println!("Checksum: {}", value.checksum);
}

fn benchmark_case_json(value: &CaseMetrics) -> serde_json::Value {
    serde_json::json!({
        "average_nanoseconds": value.avg_ns,
        "standard_deviation_nanoseconds": value.stddev_ns,
        "average_tokens_per_second": value.avg_tokens_per_second,
        "standard_deviation_tokens_per_second": value.stddev_tokens_per_second,
        "sample_nanoseconds": value.samples_ns,
        "sample_tokens_per_second": value.samples_tokens_per_second,
    })
}

pub fn benchmark_json(value: &ResultReport, inventory: &Inventory) -> String {
    serde_json::json!({
        "schema_version": 1,
        "kind": "controlled_local_inference_benchmark",
        "model_bytes": value.model_bytes,
        "request": {
            "prompt_tokens": value.prompt_tokens,
            "generation_tokens": value.generation_tokens,
            "repetitions": value.repetitions,
            "threads": value.threads,
            "requested_gpu_layers": value.requested_gpu_layers,
            "timeout_seconds": value.timeout_seconds,
        },
        "memory_preflight": {
            "status": "within_estimated_budget",
            "required_bytes": value.preflight_required_bytes,
            "available_physical_bytes": value.preflight_available_bytes,
            "available_commit_bytes": value.preflight_commit_available_bytes,
            "estimate_only": true,
        },
        "disk_preflight": {
            "status": "minimum_free_space_available",
            "required_free_bytes": value.preflight_disk_required_bytes,
            "available_free_bytes": value.preflight_disk_available_bytes,
            "scope": "minimum available space across selected model and runtime filesystems",
        },
        "runtime_build": {
            "commit": value.runtime_build_commit,
            "number": value.runtime_build_number,
        },
        "measurements": {
            "prompt_processing": benchmark_case_json(&value.prompt),
            "token_generation": benchmark_case_json(&value.generation),
            "process_wall_milliseconds": value.process_elapsed_millis,
            "timing_scope": "process wall time includes runtime startup and benchmark execution; llama-bench excludes tokenization and sampling from prompt-processing and token-generation timing",
        },
        "process_memory": {
            "peak_working_set_bytes": value.process_peak_working_set_bytes,
            "source": value.working_set_source,
            "gpu_allocations_included": false,
        },
        "gpu_inventory": inventory.to_json(),
        "claims": {
            "model_compatibility_verified": false,
            "model_gpu_fit_verified": false,
            "runtime_gpu_allocation_measured": false,
            "calibration_performed": false,
            "privacy_monitoring_performed": false,
            "user_prompt_text_supplied": false,
        },
    })
    .to_string()
}

pub fn benchmark(value: &ResultReport, inventory: &Inventory, json: bool) {
    if json {
        println!("{}", benchmark_json(value, inventory));
        return;
    }
    println!("NodeCaliper controlled local inference benchmark");
    println!("Model size: {} bytes", value.model_bytes);
    println!(
        "Prompt: {} tokens; generation: {} tokens; repetitions: {}",
        value.prompt_tokens, value.generation_tokens, value.repetitions
    );
    println!(
        "Requested threads: {}; requested GPU layers: {}",
        value.threads, value.requested_gpu_layers
    );
    print_gpu_inventory(inventory);
    println!(
        "Runtime build: {} ({})",
        value.runtime_build_commit, value.runtime_build_number
    );
    println!(
        "Prompt processing: {:.3} tokens/s (mean, {:.3} stddev)",
        value.prompt.avg_tokens_per_second, value.prompt.stddev_tokens_per_second
    );
    println!(
        "Token generation: {:.3} tokens/s (mean, {:.3} stddev)",
        value.generation.avg_tokens_per_second, value.generation.stddev_tokens_per_second
    );
    println!(
        "Benchmark process wall time: {} ms",
        value.process_elapsed_millis
    );
    println!(
        "Process peak working set: {} bytes ({})",
        optional_number(value.process_peak_working_set_bytes),
        value.working_set_source
    );
    println!(
        "Memory preflight estimate: {} required / {} available bytes",
        value.preflight_required_bytes, value.preflight_available_bytes
    );
    println!(
        "OS commit headroom: {} available bytes",
        value.preflight_commit_available_bytes
    );
    println!(
        "Disk headroom across selected filesystems: {} required / {} available bytes",
        value.preflight_disk_required_bytes, value.preflight_disk_available_bytes
    );
    println!("The runtime benchmark excludes tokenization and sampling.");
    println!("Working set may omit GPU allocations; requested layers do not verify GPU use.");
    println!("Calibration, privacy monitoring, and model compatibility are not verified.");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assessment::evaluate;
    use crate::hardware::Memory;
    use serde_json::Value;

    fn benchmark_report() -> ResultReport {
        ResultReport {
            model_bytes: 1234,
            prompt_tokens: 64,
            generation_tokens: 32,
            repetitions: 1,
            threads: 1,
            requested_gpu_layers: 0,
            timeout_seconds: 120,
            preflight_required_bytes: 1_613_731_650,
            preflight_available_bytes: 2_000_000_000,
            preflight_commit_available_bytes: 2_500_000_000,
            preflight_disk_required_bytes: 1_073_741_824,
            preflight_disk_available_bytes: 3_000_000_000,
            runtime_build_commit: "deadbeef".to_owned(),
            runtime_build_number: 123,
            prompt: CaseMetrics {
                avg_ns: 1_000_000,
                stddev_ns: 0,
                avg_tokens_per_second: 64.0,
                stddev_tokens_per_second: 0.0,
                samples_ns: vec![1_000_000],
                samples_tokens_per_second: vec![64.0],
            },
            generation: CaseMetrics {
                avg_ns: 2_000_000,
                stddev_ns: 0,
                avg_tokens_per_second: 32.0,
                stddev_tokens_per_second: 0.0,
                samples_ns: vec![2_000_000],
                samples_tokens_per_second: vec![32.0],
            },
            process_elapsed_millis: 250,
            process_peak_working_set_bytes: None,
            working_set_source: "unavailable",
        }
    }

    #[test]
    fn cpu_probe_checksum_is_lossless_for_javascript_consumers() {
        let probe = Probe {
            iterations: 10,
            elapsed_nanos: 1000,
            checksum: u64::MAX,
        };
        let value: Value = serde_json::from_str(&cpu_probe_json(&probe)).unwrap();
        assert_eq!(value["checksum"].as_u64(), Some(u64::MAX));
        assert_eq!(value["checksum_hex"].as_str(), Some("ffffffffffffffff"));
        assert_eq!(value["inference_benchmark"].as_bool(), Some(false));
    }

    #[test]
    fn fixed_schema_preserves_null_for_missing_data() {
        let snapshot = Snapshot {
            os: "linux",
            architecture: "x86_64",
            logical_processors: Some(2),
            memory: None,
            gpu_inventory: Inventory::unavailable("test_source"),
        };
        assert_eq!(
            inspect_json(&snapshot),
            r#"{"schema_version":1,"kind":"hardware_snapshot","os":"linux","architecture":"x86_64","logical_processors":2,"memory_total_bytes":null,"memory_available_bytes":null,"memory_source":"unavailable","gpu_inventory":{"adapters":[],"source":"test_source","status":"unavailable"},"claims":{"model_gpu_fit_verified":false,"runtime_gpu_allocation_measured":false}}"#
        );
    }

    #[test]
    fn hardware_output_contains_correct_units() {
        let snapshot = Snapshot {
            os: "linux",
            architecture: "x86_64",
            logical_processors: None,
            memory: Some(Memory {
                total_bytes: 4096,
                available_bytes: 2048,
                available_commit_bytes: None,
            }),
            gpu_inventory: Inventory::unavailable("test_source"),
        };
        assert!(inspect_json(&snapshot).contains(r#""memory_available_bytes":2048"#));
    }

    #[test]
    fn model_header_json_does_not_claim_verified_content() {
        let parsed = crate::model::parse_gguf_header(&[
            71, 71, 85, 70, 3, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0,
        ])
        .unwrap();
        let report = model_header_json(&parsed);
        assert!(report.contains(r#""contents_validated":false"#));
        assert!(report.contains(r#""tensor_count":2"#));
        assert!(!report.contains("model_file_path"));
    }

    #[test]
    fn bounded_model_summary_discloses_declared_count_and_missing_architecture() {
        use std::io::Cursor;

        let mut bytes = b"GGUF".to_vec();
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(&2u64.to_le_bytes());
        bytes.extend_from_slice(&1u64.to_le_bytes());

        let summary =
            crate::model_metadata::summarize_reader(&mut Cursor::new(&bytes), bytes.len() as u64)
                .unwrap();
        let report = model_summary_json(&summary);

        assert!(report.contains(r#""schema_version":1"#));
        assert!(report.contains(r#""metadata_entries_declared":1"#));
        assert!(report.contains(r#""metadata_entries_scanned":0"#));
        assert!(report.contains(r#""metadata_scan_complete":false"#));
        assert!(report.contains(r#""architecture":null"#));
        assert!(report.contains(r#""file_type":null"#));
        assert!(report.contains(r#""contents_validated":false"#));
        assert!(!report.contains("model_path"));
    }

    #[test]
    fn budget_output_does_not_claim_verified_inference() {
        let estimate = evaluate(100, 0, 0, Some(100)).unwrap();
        assert!(evaluation_json(&estimate).contains(r#""inference_verified":false"#));
    }

    #[test]
    fn benchmark_json_is_versioned_and_excludes_paths_and_runtime_strings() {
        let report = benchmark_json(&benchmark_report(), &Inventory::unavailable("test_source"));
        assert!(report.contains(r#""kind":"controlled_local_inference_benchmark""#));
        assert!(report.contains(r#""model_compatibility_verified":false"#));
        assert!(report.contains(r#""calibration_performed":false"#));
        assert!(report.contains("excludes tokenization and sampling"));
        assert!(report.contains(r#""peak_working_set_bytes":null"#));
        assert!(!report.contains("model_path"));
        assert!(!report.contains("runtime_path"));
        assert!(!report.contains("PRIVATE_RUNTIME_PATH"));
        assert!(!report.contains("PRIVATE_MODEL_PATH"));
    }

    #[test]
    fn benchmark_json_includes_commit_and_disk_preflight_measurements() {
        let report = benchmark_json(&benchmark_report(), &Inventory::unavailable("test_source"));
        let parsed: Value = serde_json::from_str(&report).expect("benchmark report should be JSON");

        assert_eq!(
            parsed
                .pointer("/memory_preflight/available_commit_bytes")
                .and_then(Value::as_u64),
            Some(2_500_000_000),
            "commit headroom should be reported separately from physical memory"
        );
        assert_eq!(
            parsed
                .pointer("/disk_preflight/required_free_bytes")
                .and_then(Value::as_u64),
            Some(1_073_741_824)
        );
        assert_eq!(
            parsed
                .pointer("/disk_preflight/available_free_bytes")
                .and_then(Value::as_u64),
            Some(3_000_000_000),
            "free disk space should be reported for the selected filesystems"
        );
    }
}
