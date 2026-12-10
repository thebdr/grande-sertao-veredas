#pragma once

// The tests' driver's server (C-250), compiled only with the `driver` feature.

#include <cstdint>
#include <memory>
#include <string>

#include <Spix/QtQmlBot.h>
#include <Spix/TestServer.h>

namespace oficina {

// Listens on 127.0.0.1:`port` (0: a port the system chooses) and serves Spix's commands to `bot`:
// XML-RPC over HTTP, one request a connection. The server, with the port it holds in `bound`; or
// none, with the system's reason in `why`. It stops, answering what it is answering, before the
// bot goes.
std::unique_ptr<spix::TestServer> serveTests(spix::QtQmlBot &bot, std::uint16_t port, std::uint16_t &bound,
                                             std::string &why);

} // namespace oficina
