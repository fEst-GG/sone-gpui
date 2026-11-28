use serde::Deserialize;
use sone_core::SoneError;

use super::transport::check_status;
use super::TidalClient;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TidalDevice {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "authorizedForOffline")]
    pub is_authorized_for_offline: bool,
    #[serde(default)]
    pub authorized_for_offline_date: Option<String>,
}

#[derive(Deserialize)]
struct DevicePage {
    items: Vec<TidalDevice>,
}

impl TidalClient {
    pub async fn fetch_authorized_devices(
        &self,
        user_id: u64,
    ) -> Result<Vec<TidalDevice>, SoneError> {
        let page: DevicePage = self
            .api_get(
                &format!("/users/{user_id}/clients"),
                &[("filter", "AUTHORIZED"), ("limit", "50")],
            )
            .await?;
        Ok(page.items)
    }

    pub async fn register_offline_device(&self, name: &str) -> Result<TidalDevice, SoneError> {
        let user_id = self.user_id().ok_or(SoneError::NotAuthenticated)?;
        if self.session_device().is_none() {
            self.get_session_info().await?;
        }
        let device = self
            .session_device()
            .ok_or_else(|| SoneError::Parse("the session names no client".into()))?;
        if device.is_authorized_for_offline {
            return Ok(device);
        }
        let response = self
            .execute(|client| {
                client
                    .post(format!(
                        "{}/users/{user_id}/clients/offline",
                        self.base_urls.api_v1
                    ))
                    .form(&[("clientId", device.id.to_string().as_str()), ("name", name)])
            })
            .await?;
        check_status(response).await?;
        let refreshed_device = match self.get_session_info().await {
            Ok(_) => self.session_device(),
            Err(error) => {
                log::warn!(
                    "[offline] the session was not read again: {}",
                    error.log_safe()
                );
                None
            }
        };
        let device = refreshed_device.unwrap_or(TidalDevice {
            name: name.to_string(),
            is_authorized_for_offline: true,
            ..device
        });
        self.set_session_device(Some(device.clone()));
        Ok(device)
    }

    pub async fn deauthorize_offline_device(&self, device_id: u64) -> Result<(), SoneError> {
        let user_id = self.user_id().ok_or(SoneError::NotAuthenticated)?;
        let response = self
            .execute(|client| {
                client.delete(format!(
                    "{}/users/{user_id}/clients/offline/{device_id}",
                    self.base_urls.api_v1
                ))
            })
            .await?;
        check_status(response).await?;
        if let Some(device) = self
            .session_device()
            .filter(|device| device.id == device_id)
        {
            self.set_session_device(Some(TidalDevice {
                is_authorized_for_offline: false,
                authorized_for_offline_date: None,
                ..device
            }));
        }
        Ok(())
    }

    pub async fn deregister_offline_device(&self) -> Result<(), SoneError> {
        let cached_device = self.session_device();
        self.get_session_info().await?;
        match self.session_device().or(cached_device) {
            Some(device) if device.is_authorized_for_offline => {
                self.deauthorize_offline_device(device.id).await
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;
