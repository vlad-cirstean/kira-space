# P807 gate

Decision: **limited**. Base `4eb229a965008ebd6ae5a5c08922d32dc74d9368`.

Confirmed clusters C = 39 across 8 families (app, concurrency, data, db, fs-process, net-ipc, text, ui). Dead candidates reported, not counted: 0.

Confirmed net LOC in the sample: prod 82, test 468.
Sample shares: prod 6.13%, test 8.73%.
Clone-density lines (jscpd plus dupl, interval union): prod 127 in sample of 7,142, test 270 of 23,570.

## Formulas

- E_loc = N_prod / s_prod + N_test / s_test
- E_sig = sum over passes of N_p x d_p(repo) / d_p(sample); a pass without sample clones falls back to 1 / s_p
- E = min(E_loc, E_sig); E_det = r x sum of estLines of repo-wide signal candidates (reported, not gated)
- GO: E >= 2.00% of prod LOC and C >= 5 across >= 2 families. NO-GO: E < 0.50% or C < 2. Else limited GO.

## Figures

- E_loc 6,697, E_sig 45,460, E_det 257 lines.
- E (decision) 6,697; low (upheld only) 5,506, high (upheld plus weakened with overrides) 6,697.
- Thresholds on prod LOC 450,285: GO 9,006, NO-GO 2,251.
- No single cluster holds over 50% of the total.

## Bias

Calibration slices are chosen, not random: dense, interface-parallel code (dbmcp, connections, studio API, dbmcpflow). E_loc overstates; E_sig corrects with clone density, so the lower figure decides.

## Limited GO scope

Families: app, concurrency, data, db, fs-process, net-ipc, text, ui. 10 slices: S013, S014, S015, S055, S056, S057, S058, T010, T011, T012.

## Confirmed clusters

| id | type | netLoc | refute |
|----|------|--------|--------|
| C-60ef65e0 | pattern | 60 | upheld |
| C-46cd6cbf | pattern | 38 | upheld |
| C-3ffd2b1c | pattern | 30 | upheld |
| C-8edc41d0 | pattern | 29 | upheld |
| C-f8d6dac3 | pattern | 28 | weakened |
| C-15d50918 | pattern | 22 | upheld |
| C-1bc114b2 | pattern | 22 | upheld |
| C-d4af29e7 | pattern | 22 | upheld |
| C-61768f28 | dup | 21 | weakened |
| C-739c8de6 | dup | 21 | upheld |
| C-7ca06739 | pattern | 20 | upheld |
| C-fdd220c5 | pattern | 20 | upheld |
| C-4f60fc1b | dup | 18 | upheld |
| C-08e89721 | pattern | 16 | upheld |
| C-ee0f634a | dup | 16 | upheld |
| C-5164fa08 | dup | 14 | weakened |
| C-87aeb031 | dup | 14 | upheld |
| C-cbdd9992 | dup | 12 | weakened |
| C-1b0dc831 | dup | 11 | upheld |
| C-48157475 | dup | 10 | upheld |
| C-5afed03b | dup | 10 | upheld |
| C-9f777bae | pattern | 10 | upheld |
| C-aa80467e | dup | 10 | upheld |
| C-fa8053eb | dup | 9 | upheld |
| C-413eaeca | pattern | 8 | upheld |
| C-6fbc691b | dup | 8 | upheld |
| C-17429023 | dup | 7 | upheld |
| C-3bd62c76 | dup | 7 | upheld |
| C-56034ad5 | pattern | 7 | weakened |
| C-2d567cee | dup | 5 | upheld |
| C-ade71bbe | pattern | 5 | weakened |
| C-11fa8ca8 | pattern | 4 | upheld |
| C-785c9cb6 | dup | 4 | upheld |
| C-d1d4a6a0 | pattern | 4 | weakened |
| C-391d6836 | dup | 2 | weakened |
| C-7350068b | pattern | 2 | weakened |
| C-92207c83 | pattern | 2 | weakened |
| C-276dff46 | dup | 1 | weakened |
| C-32062aa5 | dup | 1 | upheld |
