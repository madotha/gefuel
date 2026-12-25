<script lang="ts">
	import Users from '#lib/admin/Users.svelte';

	let { data } = $props();
</script>

<Users me={data.me} />
