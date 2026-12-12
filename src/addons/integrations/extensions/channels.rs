//! Messaging channel adapters are independent add-ons. They share the
//! persisted conversation/room journal but never own model execution.
use super::{globally_enabled,Extension};
use crate::{engine::{channel_adapter,discord,owner_relay,telegram},state::AppState};

/// Starts the adapter supervisors, not any external channel connection.
/// Every driver consults the policy on each poll/flush; switching the
/// extension off stops external traffic without restarting the Rust core.
pub fn start_inbound(state:AppState){
    discord::start(state.clone());
    telegram::start(state.clone());
    // Bus subscriber for owner relay reports (approval requests, terminal
    // jobs). It never owns a transport; it only writes reports into the room
    // ledger that the channel flushes already deliver.
    owner_relay::start(state);
}
pub fn start_outbound(state:AppState){
    channel_adapter::start(state);
}
pub fn enabled(state:&AppState)->bool{
    globally_enabled(state,Extension::Channels)
}
/// A configured connection can be muted by its room/agent policy without
/// disrupting any other messenger or the core session ledger.
pub fn enabled_binding(state:&AppState,config:&serde_json::Value)->bool{
    if !enabled(state) || config["enabled"]!=true {return false;}
    if let Some(room_id)=config[crate::fields::identity::ROOM_ID].as_str(){
        if let Some(room)=state.store.get(crate::kinds::room::ROOM,room_id) {
            if room["extensions"]["channels"]==false {return false;}
            let session_id=room[crate::fields::identity::SESSION_ID].as_str()
                .map(str::to_string).unwrap_or_else(||format!("room:{room_id}"));
            if state.store.get(crate::kinds::session::SESSION,&session_id).is_some_and(|record|
                record["extensions"]["channels"]==false) {return false;}
        }
    }
    if let Some(agent)=config[crate::fields::identity::AGENT_ID].as_str(){
        if state.store.get(crate::kinds::agent::AGENT,agent).is_some_and(|record|
            record["extensions"]["channels"]==false) {return false;}
    }
    true
}
