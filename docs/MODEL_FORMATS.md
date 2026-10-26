# Model format support

NodeCaliper recognizes selected aspects of GGUF, the file format used by
GGML-based model runtimes. It does **not** provide complete GGUF validation
or guarantee model compatibility.

Authoritative format references:
- [ggml GGUF specification](https://github.com/ggml-org/ggml/blob/master/docs/gguf.md)
- [ggml GGUF declarations](https://github.com/ggml-org/ggml/blob/master/include/gguf.h)

## Implemented commands

| CLI command | Observation | Bound |
| --- | --- | --- |
| `model-header` | Little-endian GGUF v2/v3, tensor and metadata counts | Exactly 24 header bytes |
| `model-summary` | Selected architecture, numeric file type, and scanned count | At most 1 MiB prefix and 128 entries |
| `model-validate` | Metadata encoding and tensor-table structure, supported tensor sizes, aligned offsets, non-overlapping extents, and file bounds | At most 64 MiB traversed; 65,536 metadata entries and tensors; 64-byte tensor names; 1 MiB alignment; 1,000,000 array items |
| `evaluate --model-file` | Local file length, for an approximate memory budget | Filesystem metadata only |

Metadata traversal recognizes the GGUF primitive type widths and can skip
simple arrays when within the configured limits. Nested arrays and unusually
large metadata are not scanned to completion. A conservative incomplete
result is preferred to unbounded work.

An architecture is shown only when it matches a fixed allowlist of known
public identifiers. Unknown values are omitted. Arbitrary names, descriptions,
prompt templates, paths and tokens are not included in JSON reports.

Duplicate or incorrectly typed `general.architecture` or
`general.file_type` fields prevent a complete-scan result.
A successful bounded scan does not prove semantic validity of every value.

`model-validate` traverses the declared metadata entries and tensor table
within fixed limits. It validates GGML type layouts for IDs 0-3, 6-30,
34-35, and 39-42; removed, unknown, or otherwise unsupported types are
rejected. It checks positive dimensions, quantized first-dimension divisibility,
checked tensor-size arithmetic, aligned relative offsets, non-overlapping
extents, and those extents against the opened file's length. It retains tensor
names only in a bounded in-memory set for duplicate detection; names and
arbitrary metadata values are never included in reports.

Metadata keys are required to be ASCII. Tensor names and scalar or array
metadata string values are checked as UTF-8. String values are validated in
fixed-size chunks without retaining or interpreting their contents, matching
the [GGUF string definition](https://github.com/ggml-org/ggml/blob/master/docs/gguf.md).

The structural command does not read tensor payloads. It therefore does not
check payload bytes, weight integrity, semantic correctness of every metadata
value, model authenticity, or inference-runtime compatibility. A successful
report sets `structure_validated: true`, while
`tensor_payloads_read`, `contents_validated`, and
`runtime_compatibility_verified` are false. The traversal caps are deliberate;
files exceeding them are rejected with a bounded error.

## Not established

- tensor payload bytes, weight integrity, or all semantic GGUF metadata rules;
- big-endian format support;
- model authenticity, provenance, permissions, or licensing;
- compatibility with an inference runtime or hardware;
- measured tokens per second, context memory, or startup costs;
- privacy or network behavior of any inference process;
- immutable or race-free model-file contents.

Selected files can change during inspection, and the metadata scan
does not establish an adversarially race-free file-handle guarantee.

## Native release acceptance

Native tests must exercise valid and malformed headers, duplicate and
wrongly typed metadata, unknown identifiers, oversized strings and arrays,
partial reads, budget ceilings, scoped fixture cleanup, and absence of
private model strings or file paths in output.

`metadata_entries_declared` is taken from the untrusted GGUF header;
`metadata_entries_scanned` is the number of entries traversed within
resource limits. Their difference helps explain incomplete results.

`metadata_scan_complete: true` on `model-summary` means only that the bounded
prefix traversal finished the declared metadata entries. It never implies
`contents_validated: true`. `model-validate` completes its narrower structural
checks only when the command exits successfully; this also never implies
`contents_validated: true` or runtime compatibility.
