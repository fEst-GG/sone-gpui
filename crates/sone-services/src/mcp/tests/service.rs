use serde_json::Value;
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

use super::{answer_calls, make_config, make_request, Exchange, DEADLINE, TOKEN};
use crate::mcp::{McpService, McpStatus};

const OTHER_TOKEN: &str = "fedcba9876543210fedcba9876543210";

async fn read_next_status(statuses: &mut UnboundedReceiver<McpStatus>) -> McpStatus {
    timeout(DEADLINE, statuses.recv()).await.unwrap().unwrap()
}

async fn find_free_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

async fn ping(port: u16, token: &str) -> u16 {
    let body = make_request(1, "ping", Value::Null);
    let reply = Exchange::post(port, &body)
        .with_path(&format!("/{token}/mcp"))
        .send(port)
        .await;
    reply.status
}

fn spawn_service() -> (McpService, UnboundedReceiver<McpStatus>) {
    let (service, statuses, calls) = McpService::spawn(&tokio::runtime::Handle::current());
    answer_calls(calls);
    (service, statuses)
}

#[tokio::test]
async fn enabling_serves_the_token_url_and_disabling_closes_the_port() {
    let (service, mut statuses) = spawn_service();
    let port = find_free_port().await;
    service.configure(Some(make_config(port, TOKEN)));
    let url = format!("http://127.0.0.1:{port}/{TOKEN}/mcp");
    assert_eq!(
        read_next_status(&mut statuses).await,
        McpStatus::Running { url }
    );
    assert_eq!(ping(port, TOKEN).await, 200);
    service.configure(None);
    assert_eq!(read_next_status(&mut statuses).await, McpStatus::Stopped);
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
}

#[tokio::test]
async fn a_busy_port_is_reported_as_a_failure() {
    let (service, mut statuses) = spawn_service();
    let blocker = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = blocker.local_addr().unwrap().port();
    service.configure(Some(make_config(port, TOKEN)));
    let message = format!("Port {port} is already in use");
    assert_eq!(
        read_next_status(&mut statuses).await,
        McpStatus::Failed { message }
    );
}

#[tokio::test]
async fn replacing_the_token_keeps_the_port_and_retires_the_old_url() {
    let (service, mut statuses) = spawn_service();
    service.configure(Some(make_config(0, TOKEN)));
    let McpStatus::Running { url } = read_next_status(&mut statuses).await else {
        panic!("the server did not start");
    };
    let port: u16 = url.split([':', '/']).nth(4).unwrap().parse().unwrap();
    let replacements = [(0, OTHER_TOKEN, TOKEN), (port, TOKEN, OTHER_TOKEN)];
    for (requested_port, token, old_token) in replacements {
        let result_receiver = service.replace(
            make_config(requested_port, token),
            make_config(requested_port, old_token),
        );
        assert_eq!(
            timeout(DEADLINE, result_receiver).await.unwrap().unwrap(),
            Ok(())
        );
        let url = format!("http://127.0.0.1:{port}/{token}/mcp");
        assert_eq!(
            read_next_status(&mut statuses).await,
            McpStatus::Running { url }
        );
        assert_eq!(ping(port, token).await, 200);
        assert_eq!(ping(port, old_token).await, 404);
    }
}

#[tokio::test]
async fn a_replacement_that_cannot_bind_falls_back_to_the_old_config() {
    let (service, mut statuses) = spawn_service();
    let port = find_free_port().await;
    service.configure(Some(make_config(port, TOKEN)));
    read_next_status(&mut statuses).await;
    let blocker = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let busy_port = blocker.local_addr().unwrap().port();
    let result_receiver = service.replace(
        make_config(busy_port, OTHER_TOKEN),
        make_config(port, TOKEN),
    );
    let message = format!("Port {busy_port} is already in use");
    assert_eq!(
        timeout(DEADLINE, result_receiver).await.unwrap().unwrap(),
        Err(message)
    );
    let url = format!("http://127.0.0.1:{port}/{TOKEN}/mcp");
    assert_eq!(
        read_next_status(&mut statuses).await,
        McpStatus::Running { url }
    );
    assert_eq!(ping(port, TOKEN).await, 200);
}

#[tokio::test]
async fn quitting_closes_the_port() {
    let (service, mut statuses) = spawn_service();
    let port = find_free_port().await;
    service.configure(Some(make_config(port, TOKEN)));
    read_next_status(&mut statuses).await;
    timeout(DEADLINE, service.quit()).await.unwrap().unwrap();
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
}

#[tokio::test]
async fn a_replacement_overtaken_by_a_new_config_is_answered() {
    let (service, mut statuses) = spawn_service();
    let port = find_free_port().await;
    service.configure(Some(make_config(port, TOKEN)));
    read_next_status(&mut statuses).await;

    let result_receiver = service.replace(make_config(port, OTHER_TOKEN), make_config(port, TOKEN));
    service.configure(None);

    let result = timeout(DEADLINE, result_receiver).await.unwrap();
    assert!(matches!(result, Ok(Err(_))), "{result:?}");
    assert_eq!(read_next_status(&mut statuses).await, McpStatus::Stopped);
}
