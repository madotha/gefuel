<script lang="ts">
	import InstanceDetails from '#lib/admin/InstanceDetails.svelte';
	import Section from '#lib/admin/Section.svelte';
	import { m } from '#lib/paraglide/messages.js';
</script>

<Section title={m.admin_section()}>
	<InstanceDetails />
</Section>
