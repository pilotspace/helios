//! In-process MCP transport pair for same-process client/server communication.
//!
//! Uses two [`tokio::sync::mpsc`] channels wrapped in rmcp's
//! [`SinkStreamTransport`] to create a bidirectional transport with zero
//! network overhead.
//!
//! # Message flow
//!
//! ```text
//! ClientTransport ──(ClientJsonRpcMessage)──► ServerTransport
//! ServerTransport ──(ServerJsonRpcMessage)──► ClientTransport
//! ```
//!
//! # Usage
//!
//! ```rust,no_run
//! use helios_mcp::inprocess::InProcessTransportPair;
//!
//! let pair = InProcessTransportPair::new(64);
//! let (client_transport, server_transport) = pair.split();
//! // Pass each half to the respective rmcp client/server task.
//! ```

use rmcp::model::{ClientJsonRpcMessage, ServerJsonRpcMessage};
use rmcp::transport::sink_stream::SinkStreamTransport;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tokio_util::sync::PollSender;

/// The default channel buffer size used by [`InProcessTransportPair::with_default_buffer`].
pub const DEFAULT_BUFFER_SIZE: usize = 64;

/// Client-side half of an in-process MCP transport.
///
/// - **Sink item**: [`ClientJsonRpcMessage`] — messages the client sends *to* the server.
/// - **Stream item**: [`ServerJsonRpcMessage`] — messages the client receives *from* the server.
pub type ClientTransport =
    SinkStreamTransport<PollSender<ClientJsonRpcMessage>, ReceiverStream<ServerJsonRpcMessage>>;

/// Server-side half of an in-process MCP transport.
///
/// - **Sink item**: [`ServerJsonRpcMessage`] — messages the server sends *to* the client.
/// - **Stream item**: [`ClientJsonRpcMessage`] — messages the server receives *from* the client.
pub type ServerTransport =
    SinkStreamTransport<PollSender<ServerJsonRpcMessage>, ReceiverStream<ClientJsonRpcMessage>>;

/// A pair of in-process transport halves backed by two tokio mpsc channels.
///
/// Construct with [`InProcessTransportPair::new`] or
/// [`InProcessTransportPair::with_default_buffer`], then call [`split`] to
/// obtain the `(ClientTransport, ServerTransport)` pair and hand each half
/// to the appropriate rmcp task.
///
/// [`split`]: InProcessTransportPair::split
pub struct InProcessTransportPair {
    client: ClientTransport,
    server: ServerTransport,
}

impl InProcessTransportPair {
    /// Construct a new pair with the given channel buffer size.
    ///
    /// The buffer size controls how many messages can be queued in each
    /// direction before back-pressure is applied. Callers that process
    /// messages promptly should use a small value (e.g. `8`–`64`). The
    /// [`DEFAULT_BUFFER_SIZE`] constant (`64`) is a reasonable starting point.
    ///
    /// # Panics
    ///
    /// Panics if `buffer == 0`, matching [`tokio::sync::mpsc::channel`]'s
    /// documented precondition.
    #[must_use]
    pub fn new(buffer: usize) -> Self {
        // c→s channel: client sends ClientJsonRpcMessage, server receives it.
        let (tx_c2s, rx_c2s) = mpsc::channel::<ClientJsonRpcMessage>(buffer);
        // s→c channel: server sends ServerJsonRpcMessage, client receives it.
        let (tx_s2c, rx_s2c) = mpsc::channel::<ServerJsonRpcMessage>(buffer);

        let client = SinkStreamTransport::new(PollSender::new(tx_c2s), ReceiverStream::new(rx_s2c));
        let server = SinkStreamTransport::new(PollSender::new(tx_s2c), ReceiverStream::new(rx_c2s));

        Self { client, server }
    }

    /// Construct a new pair using [`DEFAULT_BUFFER_SIZE`] (`64`) as the
    /// channel buffer.
    #[must_use]
    pub fn with_default_buffer() -> Self {
        Self::new(DEFAULT_BUFFER_SIZE)
    }

    /// Consume `self` and return the `(ClientTransport, ServerTransport)` pair.
    ///
    /// Each half is [`Send`] + `'static` and can be moved into a separate
    /// [`tokio::task`] or passed to an rmcp `serve_client` / `serve_server`
    /// call.
    #[must_use]
    pub fn split(self) -> (ClientTransport, ServerTransport) {
        (self.client, self.server)
    }
}

#[cfg(test)]
mod tests {
    use rmcp::RoleClient;
    use rmcp::transport::Transport;

    use super::*;

    // ── helpers ─────────────────────────────────────────────────────────────

    /// Build a minimal `ClientJsonRpcMessage` notification using
    /// `InitializedNotification` (no-param notification — easiest to construct).
    fn client_notification() -> ClientJsonRpcMessage {
        use rmcp::model::{ClientNotification, InitializedNotification};
        ClientJsonRpcMessage::notification(ClientNotification::InitializedNotification(
            InitializedNotification::default(),
        ))
    }

    /// Build a minimal `ServerJsonRpcMessage` notification using
    /// `ToolListChangedNotification` (no-param notification).
    fn server_notification() -> ServerJsonRpcMessage {
        use rmcp::model::{ServerNotification, ToolListChangedNotification};
        ServerJsonRpcMessage::notification(ServerNotification::ToolListChangedNotification(
            ToolListChangedNotification::default(),
        ))
    }

    // ── tests ────────────────────────────────────────────────────────────────

    /// Test 1: InProcessTransportPair::new(buffer) constructs without panic.
    #[test]
    fn new_constructs_without_panic() {
        let _pair = InProcessTransportPair::new(16);
    }

    /// Test 2: with_default_buffer() constructs with default buffer size 64.
    #[test]
    fn with_default_buffer_constructs() {
        let _pair = InProcessTransportPair::with_default_buffer();
    }

    /// Test 3: split() returns two typed transport halves (compile-time check).
    #[test]
    fn split_returns_two_halves() {
        let pair = InProcessTransportPair::new(8);
        let (_client, _server): (ClientTransport, ServerTransport) = pair.split();
    }

    /// Test 4: bidirectional message passing — client sends, server receives.
    ///
    /// Uses `Transport::send` / `Transport::receive` from rmcp so we operate
    /// on `TxJsonRpcMessage<Role>` / `RxJsonRpcMessage<Role>` directly —
    /// `SinkStreamTransport` implements `Transport<Role>`, not `futures::Stream`.
    #[tokio::test]
    async fn client_to_server_message_passing() {
        let pair = InProcessTransportPair::new(8);
        let (mut client_tx, mut server_rx) = pair.split();

        let msg = client_notification();
        <ClientTransport as Transport<RoleClient>>::send(&mut client_tx, msg)
            .await
            .expect("client send should succeed");

        let received = <ServerTransport as Transport<rmcp::RoleServer>>::receive(&mut server_rx)
            .await
            .expect("server should receive a message");

        assert!(
            matches!(received, rmcp::model::ClientJsonRpcMessage::Notification(_)),
            "server should receive a notification"
        );
    }

    /// Test 5: server sends, client receives.
    #[tokio::test]
    async fn server_to_client_message_passing() {
        let pair = InProcessTransportPair::new(8);
        let (mut client_rx, mut server_tx) = pair.split();

        let msg = server_notification();
        <ServerTransport as Transport<rmcp::RoleServer>>::send(&mut server_tx, msg)
            .await
            .expect("server send should succeed");

        let received = <ClientTransport as Transport<RoleClient>>::receive(&mut client_rx)
            .await
            .expect("client should receive a message");

        assert!(
            matches!(received, rmcp::model::ServerJsonRpcMessage::Notification(_)),
            "client should receive a notification"
        );
    }

    /// Test 6: drop-propagation — dropping the client transport causes the
    /// server's receive to return `None` (stream exhausted).
    #[tokio::test]
    async fn drop_client_sender_ends_server_stream() {
        let pair = InProcessTransportPair::new(8);
        let (client_transport, mut server_transport) = pair.split();

        // Drop the client transport — closes the c→s channel.
        drop(client_transport);

        let item =
            <ServerTransport as Transport<rmcp::RoleServer>>::receive(&mut server_transport).await;
        assert!(
            item.is_none(),
            "server stream should end after client sender dropped"
        );
    }

    /// Test 7: both halves are `Send + 'static` (verified by spawning into tasks).
    #[tokio::test]
    async fn both_halves_are_send_static() {
        let pair = InProcessTransportPair::new(4);
        let (client, server) = pair.split();

        let h1 = tokio::spawn(async move {
            let _c = client;
        });
        let h2 = tokio::spawn(async move {
            let _s = server;
        });
        h1.await.expect("client task should not panic");
        h2.await.expect("server task should not panic");
    }
}
