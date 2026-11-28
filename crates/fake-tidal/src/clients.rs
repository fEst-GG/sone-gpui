use serde_json::{json, Value};

use crate::collection::{format_time, FakeState, Reply};
use crate::request::FakeRequest;

pub const OFFLINE_DEVICE_LIMIT: usize = 5;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FakeClient {
    pub id: u64,
    pub name: String,
    pub is_authorized_for_offline: bool,
    pub authorized_for_offline_date: Option<String>,
}

impl FakeState {
    pub fn add_authorized_client(&mut self, id: u64, name: &str) {
        let date = format_time(self.tick());
        self.clients.push(FakeClient {
            id,
            name: name.into(),
            is_authorized_for_offline: true,
            authorized_for_offline_date: Some(date),
        });
    }

    pub fn session_client(&self) -> Option<&FakeClient> {
        self.clients
            .iter()
            .find(|client| client.id == self.session_client_id)
    }

    pub(crate) fn describe_session_client(&self) -> Value {
        self.session_client()
            .map(describe_client)
            .unwrap_or(Value::Null)
    }

    pub(crate) fn apply_clients(
        &mut self,
        method: &str,
        rest: &[&str],
        request: &FakeRequest,
    ) -> Reply {
        match (method, rest) {
            ("GET", []) => self.list_clients(request),
            ("POST", ["offline"]) => self.authorize_client(request),
            ("DELETE", ["offline", id]) => self.deauthorize_client(id),
            _ => Reply::not_found(),
        }
    }

    fn list_clients(&self, request: &FakeRequest) -> Reply {
        let is_authorized_only = request.query("filter") == "AUTHORIZED";
        let clients: Vec<&FakeClient> = self
            .clients
            .iter()
            .filter(|client| !is_authorized_only || client.is_authorized_for_offline)
            .collect();
        let items: Vec<Value> = clients
            .iter()
            .take(request.number("limit", 10))
            .map(|client| describe_client(client))
            .collect();
        Reply::json(json!({
            "limit": request.number("limit", 10),
            "offset": 0,
            "totalNumberOfItems": clients.len(),
            "items": items,
        }))
    }

    fn authorize_client(&mut self, request: &FakeRequest) -> Reply {
        let Ok(id) = request.form("clientId").parse::<u64>() else {
            return Reply::error(400, json!({ "status": 400 }));
        };
        if !self.clients.iter().any(|client| client.id == id) {
            return Reply::not_found();
        }
        let authorized_count = self
            .clients
            .iter()
            .filter(|client| client.is_authorized_for_offline && client.id != id)
            .count();
        if authorized_count >= OFFLINE_DEVICE_LIMIT {
            return Reply::error(
                400,
                json!({ "status": 400, "subStatus": 1007, "userMessage": "Too many devices" }),
            );
        }
        let date = format_time(self.tick());
        let name = request.form("name");
        let Some(client) = self.clients.iter_mut().find(|client| client.id == id) else {
            return Reply::not_found();
        };
        client.is_authorized_for_offline = true;
        client.authorized_for_offline_date = Some(date);
        client.name = name;
        Reply::text(200, String::new())
    }

    fn deauthorize_client(&mut self, id: &str) -> Reply {
        let id = id.parse::<u64>().unwrap_or_default();
        let Some(client) = self.clients.iter_mut().find(|client| client.id == id) else {
            return Reply::not_found();
        };
        client.is_authorized_for_offline = false;
        client.authorized_for_offline_date = None;
        Reply::text(204, String::new())
    }
}

fn describe_client(client: &FakeClient) -> Value {
    json!({
        "id": client.id,
        "name": client.name,
        "authorizedForOffline": client.is_authorized_for_offline,
        "authorizedForOfflineDate": client.authorized_for_offline_date,
        "numberOfOfflineAlbums": 0,
        "numberOfOfflinePlaylists": 0,
    })
}
