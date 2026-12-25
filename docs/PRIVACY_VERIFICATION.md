# Privacy verification design

**Status: proposed work.** NodeCaliper does not yet monitor network activity,
audit other applications, detect surveillance, or provide censorship resistance.
This document specifies the verification contract required before any such
capability can be advertised.

The benchmark command does not implement this proposed monitoring. It runs an
explicitly selected third-party runtime with the user's normal file and network
permissions. Clearing the inherited environment except an explicit allowlist of
non-credential OS lookup, temporary-path, locale and GPU visibility settings
is a limited credential precaution, not a sandbox or an offline/privacy guarantee.
No network observations are collected or reported.

The local hardware report now includes bounded GPU adapter descriptions and
vendor/device IDs where the operating system exposes them. These fields can
identify hardware and are returned only in the requested local output; they are
not uploaded. Adapter LUIDs, PnP paths, serial numbers, model/runtime paths and
traffic data are excluded. GPU inventory is separate from any future process-
scoped network observation and says nothing about runtime network behavior.

## Who a future feature must serve

Local AI deployments may be useful to journalists, human rights defenders,
community organizations, and people who need to work during unreliable or
restricted connectivity. A tool that merely runs offline in a demonstration
cannot prove that an entire AI stack will remain private.

Before implementation, the project needs field-informed requirements from
people familiar with these risks. A funding application must not invent users,
pilot partners, endorsements, demonstrated impact, or a threat model.

## Threat model and boundaries

The first proposed audit would examine only one explicitly selected,
user-owned local inference process. Its scope must be visible to the user and
recorded in the report. It will not inspect unrelated processes, personal
documents, browser profiles, messaging content, or other accounts.

Potential failures include:

* an inference runtime making an unexpected remote connection;
* model initialization that fetches content without clear consent;
* incomplete observations caused by inadequate privileges, short capture
  intervals, encrypted or multiplexed transport, or OS limitations;
* a test subprocess surviving cancellation or a resource-pressure failure;
* logs accidentally containing tokens, private paths, or network payloads.

The security goal is **repeatable, appropriately bounded observation**. A
measurement of zero observed destinations is never a guarantee of no possible
exfiltration or of overall device security.

## Proposed workflow

1. Display the selected executable, intended observation scope, privilege
   requirements, resource cap, and expected side effects.
2. Require an explicit user action before launching or instrumenting an
   external process. Do not change host firewall rules or system settings.
3. Preflight OS support, disk space, memory budget, and permission model.
   Unsupported instrumentation must return "unverified," not "secure."
4. Start only the owned process under bounded CPU, memory, time and output
   budgets, and track its process tree.
5. Capture aggregate destination metadata without packet payloads, model
   prompts, document bodies, or unnecessary identifying information.
6. Cancel and reap owned children on timeout, user cancellation, or failure.
7. Produce a privacy-safe report documenting observation window, method,
   visibility limits, tool versions, and incomplete evidence.
8. Run deliberate negative controls where the owned test process makes an
   expected outbound connection, and demonstrate that the detector identifies
   it. Separately test false positives, restricted privileges and failure
   recovery.

## Required evidence before release

* Unit tests for policy decisions, redaction, invalid input and timeout math.
* Native Windows and Linux integration tests of the actual selected process.
* Deliberate network negative controls and an independently observed trace.
* Hard limits and verified cleanup of owned children, including failure cases.
* Privacy review of all report fields and temporary evidence retention.
* Human review of warnings for ambiguity and overstated privacy claims.
* Published coverage and failure limitations on each supported platform.

The risk of misinforming a high-risk user is a release-blocking defect.
