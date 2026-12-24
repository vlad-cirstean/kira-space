import { z } from 'zod';

// `.default(false)` keeps layouts saved before this field valid, so the one-time widen applies.
const projectSizeSchema = /*#__PURE__*/ z.object({
  width: z.number(),
  widthUserSet: z.boolean().default(false),
});
const operationsSizeSchema = /*#__PURE__*/ z.object({ height: z.number() });
// Panel sizes are per module (keyed by the app's mode); visibility toggles stay app-wide.
const panelSizesSchema = /*#__PURE__*/ z.object({
  project: projectSizeSchema,
  operations: operationsSizeSchema,
});
const panelProjectSchema = /*#__PURE__*/ z.object({ visible: z.boolean() });
const panelOperationsSchema = /*#__PURE__*/ z.object({ visible: z.boolean() });
// ADE panel width; 0 = the list's own.
const panelAdeSchema = /*#__PURE__*/ z.object({ width: z.number() });
// Height stays user-adjustable and persisted like the other panels.
const panelCellEditorSchema = /*#__PURE__*/ z.object({ height: z.number() });

export const layoutSchema = /*#__PURE__*/ z.object({
  panel: /*#__PURE__*/ z.object({
    project: panelProjectSchema,
    operations: panelOperationsSchema,
    ade: panelAdeSchema,
    cellEditor: panelCellEditorSchema,
  }),
  modes: /*#__PURE__*/ z.record(z.string(), panelSizesSchema),
});
export type PanelSizes = z.infer<typeof panelSizesSchema>;
export type Layout = z.infer<typeof layoutSchema>;

export const layoutPatchSchema = /*#__PURE__*/ z.object({
  panel: z
    .object({
      project: panelProjectSchema.partial().optional(),
      operations: panelOperationsSchema.partial().optional(),
      ade: panelAdeSchema.partial().optional(),
      cellEditor: panelCellEditorSchema.partial().optional(),
    })
    .optional(),
  modes: z
    .record(
      z.string(),
      z.object({
        project: projectSizeSchema.partial().optional(),
        operations: operationsSizeSchema.partial().optional(),
      }),
    )
    .optional(),
});
export type LayoutPatch = z.infer<typeof layoutPatchSchema>;

export const defaultPanelSizes: PanelSizes = {
  project: { width: 260, widthUserSet: false },
  operations: { height: 200 },
};

export const defaultLayout: Layout = {
  panel: {
    project: { visible: true },
    operations: { visible: false },
    ade: { width: 0 },
    cellEditor: { height: 180 },
  },
  modes: {},
};
