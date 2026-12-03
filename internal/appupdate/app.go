package appupdate

// App names the installable app: Name goes into the checker's User-Agent, the installer's dialog
// and the log path.
type App struct{ Name string }

var Space = App{Name: "Kira Space"}
