<script lang="ts">
	import type { Vehicle } from '#lib/api/client.ts';
	import { StatusPill } from '#lib/ui/index.ts';
	import { roleName } from './people.ts';

	let { role }: { role: Vehicle['role'] } = $props();
</script>

<StatusPill kind={role === 'owner' ? 'strong' : role === 'member' ? 'value' : 'partial'}>
	{roleName(role)}
</StatusPill>
