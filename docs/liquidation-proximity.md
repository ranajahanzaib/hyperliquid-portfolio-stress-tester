# Liquidation proximity

StressLab compares a supplied snapshot liquidation price with the baseline or shocked price. The reported threshold can change as collateral and other positions change. A crossing indicates that the supplied prices crossed the threshold and provides no evidence of execution.

## Directional distance

For price `P > 0` and reported liquidation price `L > 0`, the distance fraction is

```text
long  = (P - L) / P
short = (L - P) / P
```

The simulation returns percentages by multiplying the fraction by 100. A negative distance indicates that the price is already beyond the reported threshold. Long positions cross at `P <= L` and short positions at `P >= L`. Equality counts as a crossing.

Missing or invalid prices and zero quantities produce unavailable distances. The shocked comparison holds the reported threshold fixed. It excludes changes to margin, collateral, funding, and execution. See [simulation methodology](simulation-engine.md).
