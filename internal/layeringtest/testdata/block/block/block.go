package block

import (
	_ "example/core"
	_ "example/doors"
	_ "example/help"
)

const query = `SELECT 1 FROM own JOIN theirs USING (id) JOIN both USING (id)`
