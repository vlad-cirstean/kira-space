// Package localauth is the test copy of the wire types of apps/kira-space/internal/localauth.
package localauth

type Outcome int

const Granted Outcome = 0
const Cancelled Outcome = 1
const Unavailable Outcome = 2
