# Check ownership

`record_form.py` is the independent reader and fixture builder;
the store slow check imports this same copy.

| Case | Here | Counts / interface |
| --- | --- | --- |
| A1 | `slow/check.py: Suite.a1` | Both modes: every stored example in `crates/record/examples` and every fixture `record_form.py` builds (valid, damaged and not-in-form records, and container fixtures; its `PASS A1` line prints both counts); `recordtool read` and byte-preserving `copy`, including unknown kinds. Includes scans form-1 outcomes, line geometry, pixel links and page lists. Reads the documented lasting file layout. |
| A11 | `tests/lengths.rs: a11_every_lasting_length_is_refused_before_allocation` | Every outer, name, byte-field and part length, with repaired checksums; allocator accounting checks refusal without a length-dependent allocation. Store admission is also checked in `store/tests/admission.rs`. |

Cargo runs this part's tests directly. `run.sh` takes an empty temporary folder; it keeps
builds, constructed fixtures and failure details there, without modifying this part.
