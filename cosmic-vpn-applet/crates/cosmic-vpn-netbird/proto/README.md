`daemon.proto` is NetBird's daemon API, copied unchanged from
[netbirdio/netbird](https://github.com/netbirdio/netbird/blob/v0.85.1/client/proto/daemon.proto)
at v0.85.1 (BSD-3-Clause, like the rest of NetBird's client). Protobuf ignores fields it does not
know, so older and newer daemons work with it as long as the calls the applet makes exist. To
update, copy the file from a newer tag and run the tests.
