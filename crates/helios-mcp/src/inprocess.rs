// RED phase: module stub — tests will fail to compile until implementation is complete.
// This file intentionally left with no items so the test module below drives RED.

#[cfg(test)]
mod tests {
    // InProcessTransportPair is expected to live in this module.
    // All imports reference types that do not yet exist — this is the failing RED state.
    use super::*;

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
        let (_client, _server) = pair.split();
    }

    /// Test 4: bidirectional message passing — client side sends, server side receives.
    #[tokio::test]
    async fn client_to_server_message_passing() {
        use futures::SinkExt;
        use futures::StreamExt;
        use rmcp::model::{ClientJsonRpcMessage, JsonRpcNotification, ClientNotification};

        let pair = InProcessTransportPair::new(8);
        let (mut client_tx, mut server_rx) = pair.split();

        // Build a minimal ping notification to send client → server.
        // We use the CancelledNotification as a cheap unit message.
        let msg: ClientJsonRpcMessage = ClientJsonRpcMessage::Notification(
            JsonRpcNotification {
                jsonrpc: Default::default(),
                method: "notifications/cancelled".into(),
                params: ClientNotification::Cancelled(
                    rmcp::model::CancelledNotification {
                        params: rmcp::model::CancelledNotificationParam {
                            request_id: rmcp::model::RequestId::String("test-id".into()),
                            reason: None,
                        },
                    }
                ),
            }
        );

        client_tx.send(msg.clone()).await.expect("send should succeed");
        let received = server_rx.next().await.expect("server should receive message");
        // Round-trip: the notification should match what we sent.
        assert!(matches!(received, ClientJsonRpcMessage::Notification(_)));
    }

    /// Test 5: server side sends, client side receives.
    #[tokio::test]
    async fn server_to_client_message_passing() {
        use futures::SinkExt;
        use futures::StreamExt;
        use rmcp::model::{ServerJsonRpcMessage, JsonRpcNotification, ServerNotification};

        let pair = InProcessTransportPair::new(8);
        let (mut client_rx, mut server_tx) = pair.split();

        let msg: ServerJsonRpcMessage = ServerJsonRpcMessage::Notification(
            JsonRpcNotification {
                jsonrpc: Default::default(),
                method: "notifications/tools/list_changed".into(),
                params: ServerNotification::ToolListChanged(
                    rmcp::model::ToolListChangedNotification {
                        params: rmcp::model::ToolListChangedNotificationParam {
                            meta: Default::default(),
                        },
                    }
                ),
            }
        );

        server_tx.send(msg).await.expect("send should succeed");
        let received = client_rx.next().await.expect("client should receive message");
        assert!(matches!(received, ServerJsonRpcMessage::Notification(_)));
    }

    /// Test 6: drop-propagation — dropping the sender causes the receiver's stream to end.
    #[tokio::test]
    async fn drop_sender_ends_receiver_stream() {
        use futures::StreamExt;

        let pair = InProcessTransportPair::new(8);
        let (client_transport, server_transport) = pair.split();

        // Drop the client transport (which holds the sending side for client→server).
        drop(client_transport);

        // The server's receive stream should yield None (no more messages).
        let mut server_rx = server_transport;
        let item = server_rx.next().await;
        assert!(item.is_none(), "stream should end after sender dropped");
    }

    /// Test 7: both halves are Send + 'static (compile-time assertion via spawn).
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
