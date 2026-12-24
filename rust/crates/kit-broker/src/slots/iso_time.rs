//! kit-base's ISO time under the names the slot records use. A stamp with no zone is local time, as `Date.parse` reads
//! it; the kit's own records carry `Z` or an offset.

use kit_base::clock::Clock;

pub use kit_base::iso_time::iso_string;

/// `Date.parse`; `None` for text it does not read.
pub fn date_parse(text: &str) -> Option<i64> {
    kit_base::iso_time::date_parse(text, Clock::system().utc_offset_secs)
}
