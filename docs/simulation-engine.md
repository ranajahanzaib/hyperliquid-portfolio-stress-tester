# Simulation engine

The Rust API calculates each position using signed quantity `q`, positive baseline reference price `P0`, entry price `Pe`, and market shock `s`:

```text
Ps = P0 * (1 + s)
incremental_pnl = q * (Ps - P0)
stressed_notional = abs(q) * Ps
baseline_unrealized_pnl = q * (P0 - Pe)
stressed_unrealized_pnl = q * (Ps - Pe)
```

Quantity remains fixed. A short therefore benefits from a negative price shock. Shocks at or below -100%, non-finite inputs, non-positive prices, and more than 5,000 positions are rejected.

Account equity is returned only when the caller supplies positive equity and explicitly marks collateral scope as verified. The dashboard does not set that flag. Without it, only exposure-level PnL is returned.

The instantaneous model assumes no trades, deposits, withdrawals, funding accrual, fees, slippage, market impact, or liquidation execution. Liquidation threshold distance is not a liquidation forecast.
