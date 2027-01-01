use anyhow::{anyhow, Context, Result};
use std::{
    fs,
    net::{SocketAddr, ToSocketAddrs as _},
    time,
};

use reqwest::Url;
use serde::Deserialize;

use crate::tcp_proxy::NameOverride;
use crate::CommandLineConf;

#[derive(Deserialize)]
struct RawConfig {
    description_url: Option<String>,
    period: Option<u64>,
    proxy: Option<String>,
    verbose: Option<u8>,
    iface: Option<String>,
    wait: Option<u64>,
    connect_timeout: Option<u64>,
    proxy_timeout: Option<u64>,
    stream_timeout: Option<u64>,
    name: Option<String>,
    name_suffix: Option<String>,
    media_ports: Option<Vec<String>>,
}

pub struct Config {
    pub description_url: Url,
    pub period: time::Duration,
    pub proxy: Option<SocketAddr>,
    pub broadcast_iface: Option<String>,
    pub verbose: log::LevelFilter,
    pub wait: Option<time::Duration>,
    pub connect_timeout: time::Duration,
    pub proxy_timeout: time::Duration,
    pub stream_timeout: time::Duration,
    pub name_override: Option<NameOverride>,
    /// Extra (origin port, local port) pairs to proxy.
    pub media_ports: Vec<(u16, u16)>,
}

impl TryFrom<CommandLineConf> for Config {
    type Error = anyhow::Error;

    fn try_from(conf: CommandLineConf) -> std::result::Result<Self, Self::Error> {
        get_config(conf)
    }
}

fn get_config(args: CommandLineConf) -> Result<Config> {

    let config_as_file = args
        .config
        .map(|file| fs::read_to_string(file).context("Could not open/read config file."))
        .transpose()?;

    let (
        description_url,
        period,
        proxy,
        broadcast_iface,
        verbose,
        wait,
        connect_timeout,
        proxy_timeout,
        stream_timeout,
        name,
        name_suffix,
        media_ports,
    ) = if let Some(config_file) = config_as_file {
        let raw_config: RawConfig =
            toml::from_str(&config_file).context("failed to parse config file.")?;

        let desc_url = raw_config
            .description_url
            .ok_or(anyhow!("Missing description URL"))
            .and_then(|s| Url::parse(&s).context("Bad description URL."))?;

        let period = raw_config.period;

        let proxy: Option<SocketAddr> = raw_config
            .proxy
            .as_deref()
            .map(str::parse)
            .transpose()
            .context("Bad proxy address")?;

        (
            desc_url,
            period,
            proxy,
            raw_config.iface,
            raw_config.verbose,
            raw_config.wait,
            raw_config.connect_timeout,
            raw_config.proxy_timeout,
            raw_config.stream_timeout,
            raw_config.name,
            raw_config.name_suffix,
            raw_config.media_ports.unwrap_or_default(),
        )
    } else {
        (
            args.description_url
                .ok_or(anyhow!("Missing description URL"))?,
            args.interval,
            args.proxy,
            args.iface,
            Some(args.verbose),
            args.wait,
            args.connect_timeout,
            args.proxy_timeout,
            args.stream_timeout,
            args.name,
            args.name_suffix,
            args.media_port,
        )
    };

    let period = period.or(Some(895)).map(time::Duration::from_secs).unwrap();

    let verbose = verbose.map_or(log::LevelFilter::Warn, |v| match v {
        0 => log::LevelFilter::Warn,
        1 => log::LevelFilter::Info,
        2 => log::LevelFilter::Debug,
        _ => log::LevelFilter::Trace,
    });

    // Default: 30 seconds retry interval when waiting
    let wait = wait.map(time::Duration::from_secs);

    // Default: 2 seconds HTTP connect timeout
    let connect_timeout = connect_timeout
        .map(time::Duration::from_secs)
        .unwrap_or(time::Duration::from_secs(2));

    // Default: 10 seconds TCP proxy connect timeout
    let proxy_timeout = proxy_timeout
        .map(time::Duration::from_secs)
        .unwrap_or(time::Duration::from_secs(10));

    // Default: 300 seconds (5 minutes) TCP stream read/write timeout
    let stream_timeout = stream_timeout
        .map(time::Duration::from_secs)
        .unwrap_or(time::Duration::from_secs(300));

    let name_override = match (name, name_suffix) {
        (Some(_), Some(_)) => return Err(anyhow!("'name' and 'name_suffix' cannot be used together")),
        (Some(name), None) => Some(NameOverride::Replace(name)),
        (None, Some(suffix)) => Some(NameOverride::Suffix(suffix)),
        (None, None) => None,
    };

    if let Some(NameOverride::Replace(text) | NameOverride::Suffix(text)) = &name_override {
        if text.trim().is_empty() {
            return Err(anyhow!("'name' / 'name_suffix' cannot be empty"));
        }
        // The name lives in the device description, which clients only fetch through us in proxy mode
        if proxy.is_none() {
            return Err(anyhow!("'name' / 'name_suffix' require proxy mode ('proxy' / -p)"));
        }
    }

    let media_ports = media_ports
        .iter()
        .map(|spec| parse_media_port(spec))
        .collect::<Result<Vec<_>>>()?;

    if !media_ports.is_empty() && proxy.is_none() {
        return Err(anyhow!("'media_ports' requires proxy mode ('proxy' / -p)"));
    }

    Ok(Config {
        media_ports,
        description_url,
        proxy,
        period,
        broadcast_iface,
        verbose,
        wait,
        connect_timeout,
        proxy_timeout,
        stream_timeout,
        name_override,
    })
}

/// Parse "PORT" or "ORIGIN_PORT:LOCAL_PORT".
fn parse_media_port(spec: &str) -> Result<(u16, u16)> {
    let (origin, local) = spec.split_once(':').unwrap_or((spec, spec));
    let parse = |s: &str| {
        s.trim()
            .parse::<u16>()
            .ok()
            .filter(|&p| p != 0)
            .ok_or_else(|| anyhow!("Bad media port: '{}'", spec))
    };

    Ok((parse(origin)?, parse(local)?))
}

pub fn sockaddr_from_url(url: &Url) -> Result<SocketAddr> {
    let host = url
        .host()
        .ok_or_else(|| anyhow!("URL has no host: {}", url))?;

    let port: u16 = url
        .port_or_known_default()
        .ok_or_else(|| anyhow!("URL has no port and unknown scheme: {}", url))?;

    let address = format!("{}:{}", host, port);

    let addresses: Vec<SocketAddr> = address
        .to_socket_addrs()
        .with_context(|| format!("Couldn't resolve or build socket address from URL: {}", url))?
        .collect();

    addresses
        .first()
        .copied()
        .ok_or_else(|| anyhow!("No valid socket address resolved for URL: {}", url))
}
