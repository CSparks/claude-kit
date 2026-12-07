// link-recover-fixture.mjs — the stale-incremental link failure of road-generator's zz_probe_halls test (run
// run-20261207002634-o1l0, probe-halls-2.txt lines 145-185): the lines cargo printed, with the target folder of the
// linker's /OUT: argument chosen by the caller. The undefined anon.*.llvm symbols are referenced from rg-floorplan's
// rlib, while `could not compile` names rg-buildings, the crate whose test was linking.

export const STALE_CRATE = 'rg-floorplan';
export const LINKING_CRATE = 'rg-buildings';

const REFERRER = 'librg_floorplan-b73c497e5f2f8f2c.rlib(rg_floorplan-b73c497e5f2f8f2c.6kxzor8u8h4r7oqa52sh7tmtq.1968z2e.rcgu.o):(rg_floorplan::plan::column::join_entry::h780e349502abbe6a)';

export function staleLinkLog(targetDir) {
  const out = `${targetDir}/debug/deps/zz_probe_halls-52489601474016ff.exe`.replace(/\\/g, '\\\\');
  return [
    'warning: function `run` is never used',
    '',
    'error: linking with `rust-lld.exe` failed: exit code: 1',
    '  |',
    `  = note: "rust-lld.exe" "-flavor" "link" "/NOLOGO" "<23 object files omitted>" "/OUT:${out}" "/OPT:REF,ICF" "/DEBUG"`,
    '  = note: some arguments are omitted. use `--verbose` to show all linker arguments',
    '  = note: rust-lld: error: undefined symbol: anon.0d89713ea2011ec192cd7323e6d247f3.1.llvm.9797146386573955830',
    '          >>> referenced by C:\\Users\\Chris Sparks\\.rustup\\toolchains\\1.95.0-x86_64-pc-windows-msvc\\lib\\rustlib\\src\\rust\\library\\alloc\\src\\vec\\in_place_collect.rs:269',
    `          >>>               ${REFERRER}`,
    '          >>> referenced 1 more times',
    '',
    '          rust-lld: error: undefined symbol: anon.0d89713ea2011ec192cd7323e6d247f3.6.llvm.9797146386573955830',
    '          >>> referenced by D:\\dev\\road-generator\\rapid-game\\rust\\world\\rg-floorplan\\src\\plan\\column.rs:44',
    `          >>>               ${REFERRER}`,
    '',
    'warning: `rg-buildings` (test "zz_probe_halls") generated 1 warning',
    'error: could not compile `rg-buildings` (test "zz_probe_halls") due to 1 previous error; 1 warning emitted',
    '',
  ].join('\n');
}
