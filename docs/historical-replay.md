# Historical replay

Historical replay execution remains unimplemented. The domain crate defines replay observations and coverage fields, and the source dataset contains minute candles. The current simulator applies caller-supplied instantaneous shocks.

## Intended method

For a frozen snapshot, resolve each market's baseline using information available at the snapshot time. At each later observation, use a completed candle for the same canonical market and venue. Apply the observed return to the fixed signed quantity and aggregate incremental PnL.

```text
return(t) = price(t) / baseline_price - 1
pnl(t) = quantity * (price(t) - baseline_price)
```

Report missing markets and coverage at each observation. Avoid interpolation across missing candles or substituting a different venue's price. Equity requires a verified collateral scope and the model excludes trades, funding, and fees. See [dataset provenance](dataset.md) for candle fields.
