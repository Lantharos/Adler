use std::os::fd::AsFd;

use futures_lite::StreamExt;
use zbus::message::Type;
use zbus::{Connection, Fd, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant};

const SYSTEMD: &str = "org.freedesktop.systemd1";
const PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const SLICE: &str = "app.slice";

type Properties<'a> = Vec<(&'a str, Variant<'a>)>;

pub struct Scopes(Connection);

impl Scopes {
    pub async fn on(bus: Connection) -> zbus::Result<Self> {
        bus.call_method(Some(SYSTEMD), PATH, Some(MANAGER), "Subscribe", &())
            .await?;
        Ok(Self(bus))
    }

    pub async fn start(
        &self,
        name: &str,
        description: &str,
        process: impl AsFd,
    ) -> zbus::Result<bool> {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SYSTEMD)
            .interface(MANAGER)
            .member("JobRemoved")
            .build()?;
        let mut removed = MessageStream::for_match_rule(rule, &self.0, None).await?;
        let properties: Properties<'_> = vec![
            ("PIDFDs", Variant::from(vec![Fd::from(process.as_fd())])),
            ("Slice", Variant::from(SLICE)),
            ("CollectMode", Variant::from("inactive-or-failed")),
            ("Description", Variant::from(description)),
        ];
        let auxiliary: Vec<(&str, Properties<'_>)> = Vec::new();
        self.0
            .call_method(
                Some(SYSTEMD),
                PATH,
                Some(MANAGER),
                "StartTransientUnit",
                &(name, "fail", properties, auxiliary),
            )
            .await?;
        while let Some(message) = removed.next().await {
            let (_, _, unit, result): (u32, OwnedObjectPath, String, String) =
                message?.body().deserialize()?;
            if unit == name {
                return Ok(result == "done");
            }
        }
        Ok(false)
    }

    pub async fn environment(&self) -> zbus::Result<Vec<String>> {
        let reply = self
            .0
            .call_method(
                Some(SYSTEMD),
                PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(MANAGER, "Environment"),
            )
            .await?;
        let environment: OwnedVariant = reply.body().deserialize()?;
        environment.try_into()
    }

    pub async fn stop(&self, name: &str) -> zbus::Result<()> {
        self.0
            .call_method(
                Some(SYSTEMD),
                PATH,
                Some(MANAGER),
                "StopUnit",
                &(name, "replace"),
            )
            .await?;
        Ok(())
    }
}
