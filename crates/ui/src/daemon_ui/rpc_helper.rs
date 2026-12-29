//! Centralized background RPC helpers for `wibu-ui`, replacing repeated
//! `Task::perform(async move { tokio::task::spawn_blocking(move || rpc(...)) })` blocks.

use super::DaemonMsg;
use crate::ipc::rpc;
use iced::Task;
use wibu_proto::{Request, Response};

/// Executes a blocking `wibud` RPC on Tokio's blocking pool and maps the parsed result.
pub(super) fn rpc_task<T, F, M>(req: Request, extract: F, map: M) -> Task<DaemonMsg>
where
    T: Send + 'static,
    F: FnOnce(Response) -> Result<T, String> + Send + 'static,
    M: FnOnce(Result<T, String>) -> DaemonMsg + Send + 'static,
{
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || match rpc(&req) {
                Ok(resp) => extract(resp),
                Err(e) => Err(e),
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
        },
        map,
    )
}

/// Fire-and-forget `wibud` RPC (ignores response, emits `DaemonMsg::Noop`).
pub(super) fn rpc_fire(req: Request) -> Task<DaemonMsg> {
    Task::perform(
        async move {
            let _ = tokio::task::spawn_blocking(move || {
                let _ = rpc(&req);
            })
            .await;
        },
        |_| DaemonMsg::Noop,
    )
}

/// Plays a tactile synthesized enamel SFX event via `wibud` (`PlaySfx`).
pub(super) fn sfx_task(event: &'static str) -> Task<DaemonMsg> {
    rpc_fire(Request::PlaySfx {
        event: event.into(),
    })
}
