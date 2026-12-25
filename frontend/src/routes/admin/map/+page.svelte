<script lang="ts">
	import MapSettings from '#lib/admin/MapSettings.svelte';
	import Section from '#lib/admin/Section.svelte';
	import { m } from '#lib/paraglide/messages.js';
</script>

<Section title={m.admin_map_title()}>
	<MapSettings />
</Section>
