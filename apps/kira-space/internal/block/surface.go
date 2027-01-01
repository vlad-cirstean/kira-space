package block

func (b *Block) newSurface() Surface {
	return Surface{
		In: In{
			Life: lifeDoor{b}, Sessions: sessionsDoor{b}, Audit: auditDoor{b}, Approvals: approvalsDoor{b},
			Ops: opsDoor{b}, Settings: settingsDoor{b}, Texts: textsDoor{b}, Environments: environmentsDoor{b},
			Removed: removedDoor{b},
		},
		Services: []any{
			b.Connections, b.MaskRules, b.Tree, b.Console, b.Filters, b.Queries, b.Schema, b.Http, b.Grpc,
			b.Collections, b.Variables, b.ApiConfig, b.VariablesEdit, b.Environments, b.ConnectionConfig,
			b.ResponseHistory, b.GrpcHistory, b.DataGrip, b.DbMcp, b.KeptVars, b.PreparedSvc,
		},
		Engine: b.serveEngine,
		Local:  b,
	}
}
