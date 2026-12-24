//! Asks the user through the client.
use acp::schema::v1::{
    PermissionOption, PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    ToolCallUpdate, ToolCallUpdateFields,
};
use agent_client_protocol as acp;
use std::{
    future::Future,
    task::{Context, Poll},
    time::{Duration, Instant},
};

/// The SDK dispatches on the wire thread. The host can wait here while
/// continuing to observe cancellation and transport closure.
pub(super) fn ask(
    peer: &acp::ConnectionTo<acp::Client>,
    session: &str,
    id: &str,
    title: &str,
    cancelled: impl Fn() -> bool,
) -> bool {
    if cancelled() {
        return false;
    }
    let request = RequestPermissionRequest::new(
        session.to_owned(),
        ToolCallUpdate::new(
            id.to_owned(),
            ToolCallUpdateFields::new().title(title.to_owned()),
        ),
        vec![
            PermissionOption::new("deny", "Deny", PermissionOptionKind::RejectOnce),
            PermissionOption::new("allow", "Allow once", PermissionOptionKind::AllowOnce),
        ],
    );
    let mut response = std::pin::pin!(peer.send_request(request).block_task());
    let mut cx = Context::from_waker(futures::task::noop_waker_ref());
    let start = Instant::now();
    while !cancelled() && start.elapsed() < Duration::from_secs(120) {
        if let Poll::Ready(result) = response.as_mut().poll(&mut cx) {
            return !cancelled() && result.is_ok_and(|reply| matches!(
                reply.outcome, RequestPermissionOutcome::Selected(choice) if choice.option_id.to_string() == "allow"
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}
