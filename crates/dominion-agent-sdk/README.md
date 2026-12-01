# DOMINION host contracts and historical trace replay

This crate exports data schemas and read-only historical evidence replay. It does not ship a model, scheduler, dispatcher, budget ledger, journal or agent execution engine. Pi Durable 1.7.0 is the actual runtime; Rust clients use the DOMINION HTTP SDK in `sdk/rust`. Host permission checks and external effect receipts remain product boundaries. The pre-Pi revision is `9ee848c770bd6092bb077604afe2347f7c6ac210`.
