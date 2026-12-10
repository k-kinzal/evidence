//! Both published v1 encodings must round-trip to the original record ID.
use super::{
    AcceptedSubject, ConfidentialSnapshot, LocatedSource, Pins, PublicSnapshot, RunRecord,
    SharedContent,
};
use serde::{Deserialize, Serialize};

#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct Wire {
    #[serde(skip_serializing_if = "Option::is_none")]
    executable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<SharedContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pins: Option<Pins>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plain: Option<PublicSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    public_run: Option<RunRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    replay: Option<ConfidentialSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    acquisition: Option<LocatedSource>,
}

impl<'de> Deserialize<'de> for AcceptedSubject {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = Wire::deserialize(deserializer)?;
        let (content, flat_encoding) = match (
            wire.content,
            wire.plain,
            wire.public_run,
            wire.replay,
            wire.acquisition,
        ) {
            (content, None, None, None, None) => (content, false),
            (None, Some(snapshot), run, None, None) => {
                (Some(SharedContent::Public { snapshot, run }), true)
            }
            (None, None, None, Some(snapshot), None) => {
                (Some(SharedContent::Confidential(snapshot)), true)
            }
            (None, None, None, None, Some(source)) => (Some(SharedContent::Located(source)), true),
            _ => {
                return Err(serde::de::Error::custom(
                    "inconsistent accepted subject content",
                ));
            }
        };
        Ok(Self {
            content,
            executable: wire.executable,
            pins: wire.pins,
            flat_encoding,
        })
    }
}

impl Serialize for AcceptedSubject {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut wire = Wire {
            executable: self.executable,
            pins: self.pins.clone(),
            ..Wire::default()
        };
        if self.flat_encoding {
            match &self.content {
                Some(SharedContent::Public { snapshot, run }) => {
                    wire.plain = Some(*snapshot);
                    wire.public_run.clone_from(run);
                }
                Some(SharedContent::Confidential(snapshot)) => wire.replay = Some(snapshot.clone()),
                Some(SharedContent::Located(source)) => wire.acquisition = Some(source.clone()),
                None => {}
            }
        } else {
            wire.content.clone_from(&self.content);
        }
        wire.serialize(serializer)
    }
}
