<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import { RowCard } from '#lib/ui/index.ts';
</script>

<RowCard
	icon="fuel"
	label={m.finder_entry()}
	line={m.finder_entry_hint()}
	href={resolve('/stations')}
/>
