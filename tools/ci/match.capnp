using Workerd = import "/workerd/workerd.capnp";

# ローカル試験専用。外向きの通信を無効にして試合をメモリだけで処理する。
const config :Workerd.Config = (
  services = [
    (name = "match", worker = (
      compatibilityDate = "2026-12-10",
      modules = [
        (name = "index.js", esModule = embed "../../server-do/build/index.js"),
        (name = "index_bg.wasm", wasm = embed "../../server-do/build/index_bg.wasm"),
      ],
      bindings = [(name = "MATCH_ROOM", durableObjectNamespace = "MatchRoom")],
      durableObjectNamespaces = [
        (className = "MatchRoom", uniqueKey = "edge-strike-local-duel", enableSql = true),
      ],
      durableObjectStorage = (inMemory = void),
      globalOutbound = "offline",
    )),
    (name = "offline", network = (allow = [])),
  ],
  sockets = [(name = "http", address = "127.0.0.1:0", http = (), service = "match")],
);
