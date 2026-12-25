<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import SearchField from '@theme/components/SearchField.vue';
import StatusDot from '@theme/components/StatusDot.vue';
import { Checkbox } from '@theme/components/ui/checkbox';
import { Field, FieldDescription, FieldError, FieldLabel } from '@theme/components/ui/field';
import { Input } from '@theme/components/ui/input';
import { Label } from '@theme/components/ui/label';
import { NativeSelect } from '@theme/components/ui/native-select';
import { RadioGroup, RadioGroupItem } from '@theme/components/ui/radio-group';
import {
  TagsInput,
  TagsInputInput,
  TagsInputItem,
  TagsInputItemDelete,
  TagsInputItemText,
} from '@theme/components/ui/tags-input';
import { Textarea } from '@theme/components/ui/textarea';
import { ToggleGroup, ToggleGroupItem } from '@theme/components/ui/toggle-group';
import { ref } from 'vue';
import GallerySection from '../components/GallerySection.vue';
import { gallery } from '../data';

// The forms family: the real inputs, field, search, choices, toggles and tags over the shared data.
// The ids are `kira_ui`'s, set here because the web components carry `data-slot` instead.
const f = gallery.forms;
const text = ref('');
const filled = ref(f.filled);
const notes = ref('');
const search = ref('');
const checked = ref<boolean | 'indeterminate'>(true);
const radio = ref(f.radio.selected);
const tags = ref([...f.tags.items]);
</script>

<template>
  <div class="flex flex-col gap-3 bg-bg p-3 text-fg" data-testid="gallery-forms">
    <GallerySection title="form_input: sizes, states" :width="900" :height="150">
      <div class="flex flex-wrap gap-2">
        <Input
          v-model="text"
          data-testid="input-lg"
          size="kira-lg"
          :placeholder="f.placeholder"
          aria-label="Large"
        />
        <Input v-model="filled" data-testid="input-kira" size="kira" aria-label="Kira" />
        <Input
          v-model="filled"
          data-testid="input-invalid"
          size="kira-lg"
          aria-invalid="true"
          aria-label="Invalid"
        />
        <Input
          v-model="filled"
          data-testid="input-disabled"
          size="kira-lg"
          disabled
          aria-label="Disabled"
        />
        <Input
          v-model="filled"
          data-testid="input-readonly"
          size="kira-lg"
          readonly
          aria-label="Read only"
        />
      </div>
    </GallerySection>
    <GallerySection title="form_textarea" :width="900" :height="100">
      <div class="flex gap-2">
        <Textarea
          v-model="notes"
          data-testid="textarea"
          :placeholder="f.notes"
          aria-label="Notes"
        />
        <Textarea data-testid="textarea-readonly" readonly aria-label="Read only notes" />
        <Input
          data-testid="number-disabled"
          type="number"
          size="kira-lg"
          default-value="12"
          disabled
          aria-label="Disabled count"
        />
      </div>
    </GallerySection>
    <GallerySection title="field, error_text" :width="900" :height="200">
      <div class="flex gap-4">
        <Field data-testid="field" class="w-60">
          <FieldLabel required for="field-input">{{ f.field.label }}</FieldLabel>
          <Input id="field-input" data-testid="field-input" size="kira-lg" />
          <FieldDescription>{{ f.field.description }}</FieldDescription>
        </Field>
        <Field data-testid="field" class="w-60">
          <FieldLabel for="field-invalid">{{ f.field.label }}</FieldLabel>
          <Input
            id="field-invalid"
            data-testid="field-invalid"
            size="kira-lg"
            aria-invalid="true"
          />
          <FieldError :errors="f.field.errors" />
        </Field>
      </div>
    </GallerySection>
    <GallerySection title="search_field" :width="900" :height="60">
      <div class="w-60">
        <SearchField v-model="search" data-testid="search" :placeholder="f.search.placeholder" />
      </div>
    </GallerySection>
    <GallerySection title="form_checkbox, form_radio_group" :width="900" :height="160">
      <div class="flex flex-wrap items-start gap-4">
        <Label class="flex items-center gap-2"
          ><Checkbox v-model="checked" data-testid="check" />Checked</Label
        >
        <Label class="flex items-center gap-2"
          ><Checkbox data-testid="check-off" :model-value="false" />Unchecked</Label
        >
        <Label class="flex items-center gap-2"
          ><Checkbox data-testid="check-mixed" model-value="indeterminate" />Mixed</Label
        >
        <Label class="flex items-center gap-2"
          ><Checkbox data-testid="check-disabled" disabled :model-value="false" />Disabled</Label
        >
        <RadioGroup v-model="radio" data-testid="radio" class="w-40">
          <Label v-for="o in f.radio.options" :key="o" class="flex items-center gap-2"
            ><RadioGroupItem :value="o" :aria-label="o" />{{ o }}</Label
          >
        </RadioGroup>
      </div>
    </GallerySection>
    <GallerySection title="tags_input" :width="900" :height="120">
      <div class="flex flex-wrap items-start gap-4">
        <TagsInput v-model="tags" data-testid="tags" class="w-60">
          <TagsInputItem v-for="h in tags" :key="h" :value="h">
            <TagsInputItemText />
            <TagsInputItemDelete :aria-label="f.tags.remove" />
          </TagsInputItem>
          <TagsInputInput :placeholder="f.tags.placeholder" :aria-label="f.tags.placeholder" />
        </TagsInput>
      </div>
    </GallerySection>
    <GallerySection title="field: changed" :width="900" :height="60">
      <Field data-testid="field">
        <FieldLabel>Page size<StatusDot tone="warn" label="Changed" /></FieldLabel>
        <span>200 rows</span>
      </Field>
      <ToggleGroup
        type="single"
        variant="outline"
        size="kira"
        model-value="list"
        data-testid="toggles-icon"
      >
        <ToggleGroupItem value="list" data-testid="toggles-icon-list" aria-label="list"
          ><CodiconIcon name="list-flat" :size="13" /></ToggleGroupItem
        >
        <ToggleGroupItem value="tree" data-testid="toggles-icon-tree" aria-label="tree"
          ><CodiconIcon name="list-tree" :size="13" /></ToggleGroupItem
        >
      </ToggleGroup>
    </GallerySection>
    <GallerySection title="pick_select" :width="900" :height="60">
      <NativeSelect data-testid="pick" model-value="main" aria-label="Branch">
        <option value="main">main</option>
        <option value="release" disabled>release</option>
      </NativeSelect>
    </GallerySection>
    <GallerySection title="pair_wrapping" :width="900" :height="60">
      <Input data-testid="input-pair" size="kira-lg" placeholder="Name" aria-label="Paired" />
    </GallerySection>
  </div>
</template>
