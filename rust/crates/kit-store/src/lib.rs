//! The work store, project registry, configuration, session and turn state the hooks read and write.

pub mod dispatch;
pub mod frameworks;
pub mod questions;
pub mod tickets;

pub mod agent_claims;
pub mod agent_gate_guide;
pub mod checkout_holder;
pub mod hook_limits;
pub mod ignore_state;
pub mod kit_checkout;
pub mod registry;
pub mod runtime_pin;
pub mod session_overlap;
pub mod t_session;
pub mod tool_writes;
pub mod turn_state;
pub mod writer_env;
