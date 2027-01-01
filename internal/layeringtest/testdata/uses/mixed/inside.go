package mixed

type Holder struct{ Repo Repo }

func New() Holder {
	helper()
	return Holder{}
}
