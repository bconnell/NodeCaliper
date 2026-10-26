// SPDX-License-Identifier: MPL-2.0

use crate::assessment::Evaluation;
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
    format!(
        r#"{{"schema_version":1,"kind":"hardware_snapshot","os":"{}","architecture":"{}","logical_processors":{},"memory_total_bytes":{},"memory_available_bytes":{},"memory_source":"{}"}}"#,
        snapshot.os,
        snapshot.architecture,
        optional_number(snapshot.logical_processors),
        optional_number(memory_total),
        optional_number(memory_available),
        source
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

pub fn cpu_probe_json(value: &Probe) -> String {
    format!(
        r#"{{"schema_version":1,"kind":"cpu_integer_probe","iterations":{},"elapsed_nanoseconds":{},"checksum":{},"inference_benchmark":false}}"#,
        value.iterations, value.elapsed_nanos, value.checksum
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assessment::evaluate;
    use crate::hardware::Memory;

    #[test]
    fn fixed_schema_preserves_null_for_missing_data() {
        let snapshot = Snapshot {
            os: "linux",
            architecture: "x86_64",
            logical_processors: Some(2),
            memory: None,
        };
        assert_eq!(
            inspect_json(&snapshot),
            r#"{"schema_version":1,"kind":"hardware_snapshot","os":"linux","architecture":"x86_64","logical_processors":2,"memory_total_bytes":null,"memory_available_bytes":null,"memory_source":"unavailable"}"#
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
            }),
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
}
