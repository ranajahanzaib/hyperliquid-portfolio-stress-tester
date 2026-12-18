# Leverage sensitivity and reverse stress

Open `/leverage` to explore three separate experiments. Collateral sensitivity changes equity while holding exposure fixed. Position size sensitivity scales gross and net exposure while holding equity fixed. Isolated leverage uses a specified collateral amount and side, with exposure equal to collateral times leverage.

Each matrix applies a uniform price shock. P&L is signed exposure times the shock, and stressed equity is starting equity plus P&L. The zero equity shock is negative starting equity divided by signed exposure. A balanced net position has no finite zero equity shock. A gold outline marks the closest displayed cell when the calculated boundary falls inside the grid. Select a cell to inspect its amounts.

## Sensitivity API

Post to `/api/v1/analytics/leverage-sensitivity` with a JSON body such as

```json
{
  "equity": 100000,
  "gross_exposure": 200000,
  "net_exposure": 150000,
  "isolated_collateral": 10000,
  "isolated_side": "long",
  "collateral_multipliers": [0.5, 1, 1.5],
  "size_multipliers": [0.5, 1, 1.5],
  "leverage_levels": [1, 2, 5, 10],
  "shocks": [-0.5, -0.1, 0, 0.1, 0.5]
}
```

Axes must be strictly increasing and contain at most 50 values. Shocks are fractions greater than -1 and at most 10. Each returned row includes its gross leverage, zero equity shock, and cell values.

## Reverse stress

Open `/reverse-stress` and enter starting equity, signed quantities, reference prices, optional categories, and a hypothetical margin schedule. Select a uniform, single market, category, or directional vector. Directional stress moves each market against or with its net exposure. A market with zero net exposure has no directional shock.

The solver finds 10%, 25%, 50%, and 100% equity losses analytically. For margin exhaustion it evaluates the buffer at each tier boundary and uses bounded bisection on the first interval that reaches zero. This handles a buffer that initially rises and later falls. An already exhausted buffer is reported at zero shock. Unreachable targets are explicitly labeled within the effective bound.

Margin is a progressive charge on gross exposure. Tier caps are cumulative, rates must be nondecreasing, and the final tier has no cap. The buffer is equity minus this charge. This hypothetical schedule does not model exchange margin, funding, fees, or execution. The effective bound also limits downward moves to less than 100% and upward moves to 1,000%.

## Reverse stress API

Post to `/api/v1/analytics/reverse-stress` with a JSON body such as

```json
{
  "equity": 100000,
  "positions": [
    {"market": "BTC", "quantity": 1, "reference_price": 100000, "category": "major"},
    {"market": "ETH", "quantity": -10, "reference_price": 3000, "category": "major"}
  ],
  "vector": {"type": "uniform", "direction": -1},
  "margin_tiers": [
    {"up_to": 100000, "rate": 0.05},
    {"up_to": null, "rate": 0.1}
  ],
  "max_shock": 0.9
}
```

Other vectors are `{"type":"single_market","market":"BTC","direction":-1}`, `{"type":"category","category":"major","direction":1}`, and `{"type":"directional","adverse":true}`. Direction must be -1 or 1. The response includes market weights, the effective bound, baseline margin, P&L per unit shock, a nonmonotonic buffer indicator, and each target's status and method.
