package adapters

// MongoSystemDatabase reports a database mongod owns: the tree hides it, and a masked browse
// refuses it.
func MongoSystemDatabase(name string) bool {
	return name == "admin" || name == "local" || name == "config"
}
