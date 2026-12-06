# xmip-core-contract-fixed-width

The fixed-width content contract, a technology of
[xmip-core-contract](https://github.com/xmip-io/xmip-core-contract).

Two claims. **Well-formedness is a given**: the Stream is text.
**Conformance once a layout is bound**: every record is held to it, by
length and by field, each departure naming the record and the field.

The layout language is the COBOL (Common Business-Oriented Language)
copybook, because that is what fixed-width files come with. Records are
lines where the text has line breaks, and record-length slices where it has
none. `src/copybook.rs` lists the subset read; a copybook outside it, binary
usage above all, is refused when bound, by name.

## The declaration

`src/declaration.rs`: `SETTINGS`, `reference`, the path of the copybook
records are held to, and `NAME`, `fixed-width`, the word a Validate step's
`format` names it by ([Adding a
contract](../doc/adding-a-contract.md#the-declaration)).

## Verification

The included workflow is manual-only and calls the versioned shared workflow at
`xmip-io/.github@v1`.
