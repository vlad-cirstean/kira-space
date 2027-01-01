// Command peer is the Go side of the macOS trials. It seals values with the app's own cipher,
// it alone writes to the keychain, and it reads back only what it may write: one item under a
// trial service name.
package main

import (
	"errors"
	"fmt"
	"os"
)

// program tells the bundle's two builds apart. package.sh sets it in the reader.
var program = "maker"

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "peer", program+":", err)
		os.Exit(1)
	}
}

func run(args []string) error {
	switch {
	case len(args) == 1 && args[0] == "make":
		return makeItem()
	case len(args) == 1 && args[0] == "remove":
		return removeItem()
	case len(args) == 1 && args[0] == "read":
		return readItem()
	case len(args) == 2 && args[0] == "vault":
		return vault(args[1])
	}
	return errors.New("usage: peer make | read | remove | vault <database>")
}
