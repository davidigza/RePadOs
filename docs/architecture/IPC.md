# RePadOS IPC

See [Alpha graphics](ALPHA.md) for the separate host session and current validation boundary. The original interface below remains available.

Version: 0.1.0
Wire protocol: RPAD v1

## Transport

- Unix domain stream sockets.
- Private connected socket pairs.
- No public filesystem listener.
- One handshake and one request per session.
- Maximum payload: 65536 bytes.
- Absolute session budget of two seconds for registry requests.

## Supported requests

Hello    -> HelloAck
Ping     -> Pong
ListApps -> ListApps
Status   -> Status

Invalid requests return Error.

ListApps returns newline-separated application IDs.
Status accepts an application ID and returns its state.

## Safety

- Production application launching remains disabled.
- Process mutation requests remain disabled.
- No hardware access.
- No internal storage access.
- No charging writes.

## Remaining production work

- Authentication and peer credentials.
- Inherited descriptors across independent processes.
- Persistent connections and concurrency.
- Process lifecycle integration.
- Shared graphics surfaces.
- Input event forwarding.
- Linux ARM64 runtime validation.
