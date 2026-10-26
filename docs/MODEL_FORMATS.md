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

## Not established

- GGUF tensor layout, offsets, weights, or integrity;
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

`metadata_scan_complete: true` means only that the bounded traversal
finished the declared metadata entries. It never implies
`contents_validated: true`.
