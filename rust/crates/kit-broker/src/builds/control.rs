//! Whether the operator paused the queue (`isPaused` of scripts/broker/control.mjs). Pausing and stopping are the
//! broker command and stay JavaScript; reading the marker here creates no folder and sweeps no log.

use kit_base::jspath::{self, Style};

use crate::config::{broker_paths, BrokerConfig};

pub fn is_paused(cfg: &BrokerConfig) -> bool {
    std::path::Path::new(&jspath::join(Style::native(), &[&broker_paths(cfg).home, "paused"])).exists()
}
