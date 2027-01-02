//! Asks the user through the client.
use acp::schema::v1::{
    PermissionOption, PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    ToolCallUpdate, ToolCallUpdateFields,
};
use agent_client_protocol as acp;
use phenix_sessions::{Answer, Question};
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
    question: &Question,
    cancelled: impl Fn() -> bool,
) -> Answer {
    if cancelled() {
        return Answer::Deny;
    }
    let mut choices = vec![
        (
            "deny",
            "Deny",
            PermissionOptionKind::RejectOnce,
            Answer::Deny,
        ),
        (
            "allow",
            "Allow once",
            PermissionOptionKind::AllowOnce,
            Answer::AllowOnce,
        ),
    ];
    if question.offer_chat {
        choices.push((
            "allow-chat",
            "Allow reads in this chat",
            PermissionOptionKind::AllowAlways,
            Answer::AllowInChat,
        ));
    }
    let request = RequestPermissionRequest::new(
        session.to_owned(),
        ToolCallUpdate::new(
            question.id.to_owned(),
            ToolCallUpdateFields::new().title(question.title.to_owned()),
        ),
        choices
            .iter()
            .map(|(id, name, kind, _)| PermissionOption::new(*id, *name, *kind))
            .collect(),
    );
    let mut response = std::pin::pin!(peer.send_request(request).block_task());
    let mut cx = Context::from_waker(futures::task::noop_waker_ref());
    let start = Instant::now();
    while !cancelled() && start.elapsed() < Duration::from_secs(120) {
        if let Poll::Ready(result) = response.as_mut().poll(&mut cx) {
            let Ok(RequestPermissionOutcome::Selected(choice)) = result.map(|reply| reply.outcome)
            else {
                return Answer::Deny;
            };
            let chosen = choice.option_id.to_string();
            return choices
                .iter()
                .find(|(id, ..)| *id == chosen && !cancelled())
                .map_or(Answer::Deny, |(.., answer)| *answer);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Answer::Deny
}
