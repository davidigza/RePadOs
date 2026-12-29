use repados_protocol::AppId;
use std::collections::{BTreeMap, BTreeSet};
use std::io;

pub const MAX_MANIFEST_SIZE: usize = 4096;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Capability {
    Display,
    Input,
    Telemetry,
    Audio,
    Network,
}

impl Capability {
    pub fn parse(value: &str) -> io::Result<Self> {
        match value {
            "display" => Ok(Self::Display),
            "input" => Ok(Self::Input),
            "telemetry" => Ok(Self::Telemetry),
            "audio" => Ok(Self::Audio),
            "network" => Ok(Self::Network),
            _ => Err(invalid("unknown capability")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    id: AppId,
    name: String,
    version: String,
    executable: String,
    capabilities: BTreeSet<Capability>,
}

impl Manifest {
    pub fn parse(source: &str) -> io::Result<Self> {
        if source.len() > MAX_MANIFEST_SIZE {
            return Err(invalid("manifest too large"));
        }

        let mut fields = BTreeMap::new();

        for line in source.lines() {
            let line = line.trim();

            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| invalid("invalid manifest line"))?;

            let key = key.trim();
            let value = value.trim();

            if !matches!(
                key,
                "id" | "name" | "version" | "executable" | "capabilities"
            ) {
                return Err(invalid("unknown manifest field"));
            }

            if fields.insert(key, value).is_some() {
                return Err(invalid("duplicate manifest field"));
            }
        }

        let get = |key: &str| {
            fields
                .get(key)
                .copied()
                .ok_or_else(|| invalid("missing manifest field"))
        };

        let id = AppId::parse(get("id")?)?;
        let name = get("name")?;

        if name.is_empty() || name.len() > 80 || name.chars().any(char::is_control) {
            return Err(invalid("invalid application name"));
        }

        let version = get("version")?;
        let components: Vec<_> = version.split('.').collect();

        if components.len() != 3
            || !components.iter().all(|v| {
                !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) && v.parse::<u32>().is_ok()
            })
        {
            return Err(invalid("invalid application version"));
        }

        let executable = get("executable")?;

        let binary = executable
            .strip_prefix("/usr/bin/repados-")
            .ok_or_else(|| invalid("executable outside allowed namespace"))?;

        if binary.is_empty()
            || binary.len() > 64
            || !binary.as_bytes()[0].is_ascii_lowercase()
            || !binary
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(invalid("invalid executable name"));
        }

        let mut capabilities = BTreeSet::new();
        let raw = get("capabilities")?;

        if !raw.is_empty() {
            for value in raw.split(',') {
                let capability = Capability::parse(value.trim())?;

                if !capabilities.insert(capability) {
                    return Err(invalid("duplicate capability"));
                }
            }
        }

        if capabilities.contains(&Capability::Input) && !capabilities.contains(&Capability::Display)
        {
            return Err(invalid("input requires display"));
        }

        Ok(Self {
            id,
            name: name.to_owned(),
            version: version.to_owned(),
            executable: executable.to_owned(),
            capabilities,
        })
    }

    pub fn id(&self) -> &AppId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn executable(&self) -> &str {
        &self.executable
    }

    pub fn capabilities(&self) -> &BTreeSet<Capability> {
        &self.capabilities
    }
}
