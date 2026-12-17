# Statistical risk

Statistical risk analysis remains unimplemented. The deterministic scenario engine evaluates specified shocks and provides no probability estimates.

## Methodology for future analysis

Use aligned returns from completed candles for the same market identities and observation intervals. Document the sample window, missing observations, and coverage. Cross-market dependence must be preserved when resampling returns.

For a loss distribution, value at risk is the selected loss quantile. Expected shortfall is the mean loss beyond that quantile, with the quantile convention and sample size disclosed. Volatility depends on return frequency and the chosen estimator. Report units and any annualization assumption.

Insufficient or stale observations should produce an unavailable result. Historical samples do not establish a forecast of future losses.
