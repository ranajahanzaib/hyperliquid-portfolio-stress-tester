# Data model

The Rust types live in `crates/domain`. They describe datasets, snapshots, accounts, positions, markets, collateral scopes, prices, scenarios, simulation results, and replay observations independently of HTTP and storage.

## Identity and time

`MarketId` distinguishes native markets from HIP-3 markets, which also carry a dex identifier. The constructors trim identifiers and normalize ASCII case. Use these constructors when translating source records. The original source values belong in `source_fields`.

`UtcTimestamp` stores Unix milliseconds in UTC. A snapshot is a discrete observation tied to a dataset revision. Positions refer to a snapshot, account, market, and collateral scope.

## Collateral and prices

`CollateralScope` distinguishes unified, cross, isolated, portfolio, and unverified scopes. Account values belong to a scope and should be counted once. See [portfolio analytics](portfolio-analytics.md) for the current matching rules.

`ReferencePrice` carries the source, observation time, staleness, and quality warnings. The [price resolver](api.md) prefers a verified mark, then source notional divided by absolute quantity, then the latest completed candle. It returns an unavailable price when no candidate is valid.

## Results

`StressScenario` contains scoped shocks. `SimulationRun` links the scenario and dataset revision to position and account results. Missing values and data-quality warnings carry gaps through to consumers. Historical replay types describe the intended result shape. Replay execution remains unimplemented.
