# Saudi coverage fixtures

These are deliberately small, recorded-shape fixtures for deterministic parser tests. They contain no portfolio or authentication data. ODP archive samples are marked `archive_shape_only`; they document response shapes and are never treated as current observations. Run `cargo xtask saudi-record --geo` from a Saudi network to refresh the bounded geo fixture set.

Binary workbook and Windows-1256 goldens are generated in-memory by the Rust reader tests so their exact cell and byte encodings are asserted rather than hand-edited.
