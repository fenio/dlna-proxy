# dlna-proxy

This is a fork of [Nic0w/dlnaproxy](https://github.com/Nic0w/dlnaproxy).

`dlna-proxy` enables the use of a DLNA server (e.g., MiniDLNA or [DMS](https://github.com/anacrolix/dms)) past the local network boundary.

## Use case

Let's say you're hosting a media library on a remote server. It might be because that remote server has more bandwidth, more storage, or both. It can also be your self-hosted NAS that you are trying to access from a remote location.

If you're able to connect to that server, either through a VPN or because the machine is routed directly on the Internet, `dlna-proxy` will attempt to connect to that server and if successful, it will announce it on your current LAN as if that server were there.

```
          Network boundary                 +------------------+
                ++          connect back   |                  |
     +----------++-------------------------+       you        |
     |          ||                         |                  |
     |          ||                         +---^--------------+
+----v-----+    ||   +------------+            |
| Remote   |    ||   |            +------------+
| DLNA     <----++---+ dlna-proxy |    broadcast
| Server   | fetch info           |
|          |    ++   |            |
+----------+    ||   +------------+
                ||
                ||
                ++
```

## How it works

`dlna-proxy` operates in two modes:

### Basic mode (SSDP broadcasting only)

In basic mode, `dlna-proxy` periodically fetches the device description from the remote DLNA server and broadcasts SSDP `alive` messages on the local network. This announces the remote server's presence to local DLNA clients. Clients must be able to reach the remote server directly to stream content.

### Proxy mode (with `-p` option)

When the `-p` option is specified, `dlna-proxy` also starts a local TCP proxy. This mode is essential when the remote server is not directly reachable from clients (e.g., behind a VPN that only the proxy host can access).

The TCP proxy does more than simple port forwarding - it acts as an **HTTP-aware intercepting proxy** that:

1. **Forwards client requests** to the remote DLNA server unchanged
2. **Intercepts HTTP responses** from the server
3. **Rewrites URLs in response bodies** on the fly, replacing the remote server's address with the local proxy address
4. **Adjusts Content-Length headers** when URL rewriting changes the response size

This URL rewriting is critical because DLNA servers embed their own URLs in XML descriptions, content directories, and other responses. Without rewriting, clients would receive URLs pointing to the unreachable remote server and fail to load content.

## Installation

### Docker (recommended)

```bash
docker run --network host ghcr.io/fenio/dlna-proxy:main \
  -u http://REMOTE_SERVER:PORT/rootDesc.xml -vv
```

### Binary

Download the latest binary from [Releases](https://github.com/fenio/dlna-proxy/releases) for your platform:

- **Linux**: x86_64, ARM64, ARMv7, MIPS, MIPSel
- **Windows**: x86, x86_64
- **macOS**: Intel (x86_64), Apple Silicon (ARM64)

Or build from source:

```bash
cargo build --release
```

## Usage

### Command line

```bash
dlna-proxy -u http://192.168.1.100:8200/rootDesc.xml -vv
```

### Example description URLs for various servers

Different DLNA/UPnP servers expose their root XML description at different paths and ports. Below are known working examples:

| Server / Device | Example Description URL | Notes |
| :--- | :--- | :--- |
| **MiniDLNA / ReadyMedia** | `http://192.168.1.100:8200/rootDesc.xml` | Default port is `8200` |
| **xupnpd v1** | `http://192.168.1.1:4044/dev.xml` | Commonly used on routers |
| **VBox XTi 3452** (and other `34xx` models) | `http://192.168.1.4:55555/DeviceDescription.xml` | Network TV tuner |
| **WD TV Live Hub** (integrated Twonky v5.1.9) | `http://192.168.1.2:9000/DeviceDescription.xml` | Requires delay elimination |
| **DVB receivers with `dvb2ip`** (e.g., World Vision 625A LAN, Selenga 980HD, GX6701/6702 based) | `http://192.168.1.14:8998/dvb2ip.xml` | Usually requires `-m 8999` for media streaming |
| **Synology Media Server** (DSM 7.1 / 7.4) | `http://192.168.1.24:50001/desc/device.xml` | Default port is `50001` |
| **Emby Server** | `http://192.168.1.99:8096/dlna/<ServerId>/description.xml` | Find `<ServerId>` on Linux via: `grep ServerId /var/lib/emby/logs/embyserver.txt` |


### With TCP proxy

If the remote DLNA server is not directly accessible from clients on your LAN, use the proxy option:

```bash
dlna-proxy -u http://REMOTE_SERVER:8200/rootDesc.xml -p LOCAL_IP:8200 -vv
```

This binds a local TCP proxy that forwards connections to the remote server. The proxy intercepts HTTP responses and **rewrites URLs on the fly**, replacing references to the remote server with the local proxy address. This ensures that DLNA clients receive URLs they can actually reach, even when the original server URLs in XML descriptions and other responses would be inaccessible from the client's network.

### Servers with a separate media port

Some servers serve the XML on one port and stream the media from another. By default only the description port is proxied, so clients can browse the content but may fail to play it. Add each extra port with `-m`:

```bash
dlna-proxy -u http://192.168.1.141:8998/dvb2ip.xml -p 192.168.1.50:8998 -m 8999
```

This is the case for DVB receivers running the dvb2ip app. The XML is served from port 8998, but the video comes from port 8999, for example `http://192.168.1.141:8999/stream=22.ts`. With the command above, clients get `http://192.168.1.50:8999/stream=22.ts` instead. Here `192.168.1.141` is the receiver and `192.168.1.50` is the machine running `dlna-proxy`; replace both with your own addresses.

### Change the announced name

In proxy mode, you can change the name that clients display for the server (the `friendlyName` from its device description). This is handy when the same server is also known on another network, or you want to tell it apart:

```bash
# Append text: "wdtvlivehub" becomes "wdtvlivehub (DadHouse)"
dlna-proxy -u http://REMOTE_SERVER:8200/rootDesc.xml -p LOCAL_IP:8200 -s "(DadHouse)"

# Replace the name entirely
dlna-proxy -u http://REMOTE_SERVER:8200/rootDesc.xml -p LOCAL_IP:8200 -n "Dad's media"
```

This requires `-p`, because clients only fetch the description through dlna-proxy in proxy mode. `-n` and `-s` cannot be combined. Some clients cache device names, so the new name may take a while to show up.

### Wait for server availability

If the remote server might not be available immediately (e.g., VPN not yet connected at boot), use the wait option:

```bash
dlna-proxy -u http://REMOTE_SERVER:8200/rootDesc.xml -w -vv
```

This will retry connecting every 30 seconds until the server becomes available. You can specify a custom retry interval:

```bash
dlna-proxy -u http://REMOTE_SERVER:8200/rootDesc.xml -w 10 -vv
```

### All options

```
Options:
  -c, --config </path/to/config.conf>  TOML config file
  -u, --description-url <URL>          URL pointing to the remote DLNA server's root XML description
  -d, --interval <DURATION>            Interval at which we will check the remote server's presence
                                       and broadcast on its behalf, in seconds (default: 895)
  -p, --proxy <IP:PORT>                IP address & port where to bind proxy
  -i, --iface <IFACE>                  Network interface on which to broadcast (requires root or CAP_NET_RAW)
  -w, --wait [<SECONDS>]               Wait for remote server to become available at startup.
                                       Retries every SECONDS (default: 30)
  -m, --media-port <PORT[:LOCAL_PORT]> Extra origin port to proxy, repeatable (requires --proxy)
      --connect-timeout <SECONDS>      HTTP connect timeout for fetching XML description (default: 2)
      --proxy-timeout <SECONDS>        TCP connect timeout for proxy connections to origin (default: 10)
      --stream-timeout <SECONDS>       TCP read/write timeout for active proxy streams (default: 300)
  -n, --name <NAME>                    Replace the server's announced name (requires --proxy)
  -s, --name-suffix <TEXT>             Append text to the server's announced name (requires --proxy)
  -v, --verbose...                     Verbosity level (-v = info, -vv = debug, -vvv = trace)
  -h, --help                           Print help
  -V, --version                        Print version
```

### Config file

Instead of command line arguments, you can use a TOML config file:

```bash
dlna-proxy -c /path/to/config.toml
```

Example config (`config.toml.example`):

```toml
# URL pointing to the remote DLNA server's root XML description (required)
description_url = "http://192.168.1.100:8200/rootDesc.xml"

# Interval (in seconds) at which we broadcast ssdp:alive on behalf of the remote server
# Default: 895
period = 895

# Local IP:PORT where to bind the TCP proxy
# When set, dlna-proxy will proxy TCP connections to the remote DLNA server
# and rewrite the description_url to point to this proxy address
# Optional - if not set, no proxy is started
#proxy = "192.168.1.50:8200"

# Network interface on which to broadcast SSDP messages
# Requires root or CAP_NET_RAW capability
# Optional - if not set, broadcasts on all interfaces
#iface = "eth0"

# Wait for remote server to become available at startup
# Value is the retry interval in seconds
# Optional - if not set, dlna-proxy will exit if the server is unavailable at startup
#wait = 30

# HTTP connect timeout (in seconds) for fetching XML description from remote server
# Default: 2
#connect_timeout = 2

# TCP connect timeout (in seconds) for proxy connections to origin server
# Only applies when proxy is enabled
# Default: 10
#proxy_timeout = 10

# TCP read/write timeout (in seconds) for active proxy streams
# Only applies when proxy is enabled
# Default: 300 (5 minutes)
#stream_timeout = 300

# Replace the server's announced name (friendlyName)
# Only applies when proxy is enabled; cannot be combined with name_suffix
#name = "Dad's media"

# Append text to the server's announced name, e.g. "wdtvlivehub (DadHouse)"
# Only applies when proxy is enabled; cannot be combined with name
#name_suffix = "(DadHouse)"

# Verbosity level:
#   0 = Warn (default)
#   1 = Info
#   2 = Debug
#   3+ = Trace
verbose = 1

# Extra origin ports to proxy, for servers that stream media from a port
# other than the one serving the XML. "PORT" or "ORIGIN_PORT:LOCAL_PORT".
# Only applies when proxy is enabled
#media_ports = ["9000", "9001:19001"]
#media_ports = ["9000"]
#media_ports = ["9001:19001"]
```

## Docker

### Pull the image

```bash
docker pull ghcr.io/fenio/dlna-proxy:main
```

### Run with command line arguments

```bash
docker run --network host ghcr.io/fenio/dlna-proxy:main \
  -u http://192.168.1.100:8200/rootDesc.xml \
  -p 192.168.1.50:8200 \
  -d 30 \
  -i eth0 \
  -vv
```

### Run with config file

```bash
docker run --network host \
  -v /path/to/config.toml:/config.toml \
  ghcr.io/fenio/dlna-proxy:main -c /config.toml
```

### Docker Compose

```yaml
services:
  dlna-proxy:
    image: ghcr.io/fenio/dlna-proxy:main
    network_mode: host
    restart: unless-stopped
    command: -u http://192.168.1.100:8200/rootDesc.xml -vv
```

### Notes

- `--network host` is required for SSDP multicast to work properly
- If using `-i` (interface binding), add `--cap-add=NET_RAW` or run privileged

## Home Assistant Add-on

`dlna-proxy` is also available as a Home Assistant add-on. Visit the [ha-addons repository](https://github.com/fenio/ha-addons) for installation instructions.

## Building

### Native build

```bash
cargo build --release
```

### Cross-compile for Linux (static binary)

```bash
# For x86_64
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl

# For ARM64
rustup target add aarch64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl
```

### Cross-compile for Windows

```bash
# For 64-bit Windows
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu

# For 32-bit Windows
rustup target add i686-pc-windows-gnu
cargo build --release --target i686-pc-windows-gnu
```

### Build for macOS

```bash
# For Intel Macs
rustup target add x86_64-apple-darwin
cargo build --release --target x86_64-apple-darwin

# For Apple Silicon (M1/M2/M3)
rustup target add aarch64-apple-darwin
cargo build --release --target aarch64-apple-darwin
```

## License

See [LICENSE](LICENSE) file.
