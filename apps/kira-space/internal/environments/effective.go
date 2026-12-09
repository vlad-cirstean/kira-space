package environments

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// The sources an effective variable comes from.
const (
	SourceEnvironment = KindEnvironment
	SourceCollection  = KindCollection
)

// Layer is one source of variables with the secret namespace its secret rows live in.
type Layer struct {
	Source    string
	Namespace string
	// Rows are ordered by sort order; the first of a name wins inside the layer.
	Rows []model.Variable
}

// secretRef points at one sealed secret.
type secretRef struct{ namespace, name string }

// EffectiveVariable is one name as a consumer reads it. A secret row has no Value here: stage 2
// opens it by ref.
type EffectiveVariable struct {
	Name        string `json:"name"`
	Value       string `json:"value"`
	IsSecret    bool   `json:"isSecret"`
	SecretSet   bool   `json:"secretSet"`
	Description string `json:"description"`
	Source      string `json:"source"`
	ref         secretRef
}

// Effective merges layers, highest precedence first: the first row of a name inside a layer wins,
// and a higher layer shadows every lower one for the same name. A secret shadows too when unset or
// unreadable: it stays unresolved and never falls through to a lower layer.
func Effective(layers ...Layer) []EffectiveVariable {
	seen := map[string]bool{}
	out := []EffectiveVariable{}
	for _, l := range layers {
		inLayer := map[string]bool{}
		for _, v := range l.Rows {
			if seen[v.Name] || inLayer[v.Name] {
				continue
			}
			inLayer[v.Name] = true
			e := EffectiveVariable{Name: v.Name, Description: v.Description, Source: l.Source, IsSecret: v.IsSecret}
			if v.IsSecret {
				e.SecretSet = v.SecretSet
				e.ref = secretRef{namespace: l.Namespace, name: v.SecretRef}
			} else {
				e.Value = v.Value
			}
			out = append(out, e)
		}
		for name := range inLayer {
			seen[name] = true
		}
	}
	return out
}

// layersFor reads the rows of the environment and the collection; an empty id adds no layer.
func (s *Service) layersFor(collectionID, environmentID string) ([]Layer, error) {
	var layers []Layer
	if environmentID != "" {
		rows, err := s.deps.Env.Variables(environmentID)
		if err != nil {
			return nil, err
		}
		layers = append(layers, Layer{Source: SourceEnvironment, Namespace: SecretOwner, Rows: rows})
	}
	if collectionID != "" {
		rows, err := s.deps.Collections.List(collectionID)
		if err != nil {
			return nil, err
		}
		layers = append(layers, Layer{Source: SourceCollection, Namespace: CollectionSecretOwner, Rows: rows})
	}
	return layers, nil
}

// Effective answers what a send in collectionID under environmentID reads, either id may be "".
func (s *Service) Effective(collectionID, environmentID string) ([]EffectiveVariable, error) {
	layers, err := s.layersFor(collectionID, environmentID)
	if err != nil {
		return nil, err
	}
	return Effective(layers...), nil
}

// secretRefs maps each secret name of an effective set to its sealed secret.
func secretRefs(vars []EffectiveVariable) map[string]secretRef {
	out := map[string]secretRef{}
	for _, v := range vars {
		if v.IsSecret && v.ref.name != "" {
			out[v.Name] = v.ref
		}
	}
	return out
}

// EffectiveFor answers what a send in collectionID reads when active is the environment active for
// the caller: the collection's binding accepts, ignores or replaces it.
func (s *Service) EffectiveFor(collectionID, active string) ([]EffectiveVariable, error) {
	envID, err := s.environmentFor(collectionID, active)
	if err != nil {
		return nil, err
	}
	return s.Effective(collectionID, envID)
}
