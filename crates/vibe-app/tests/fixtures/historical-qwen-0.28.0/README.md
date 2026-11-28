# Historical Qwen 0.28.0 bootstrap fixture

Exact pre-relocation manifest and bootstrap bytes, retained only for the offline
archive/copy/no-shell regression contract. This directory is outside the package
catalog; it is not a compatibility package or an installable registry source.

The published canonical `org.vibevm.qwen/qwen-code@0.28.7` Windows manifest uses
`bin/qwen.cmd`, not this historical bundled-Node/bootstrap-copy path. Tests of
that manifest are admission checks, not native execution or no-shell proof.
