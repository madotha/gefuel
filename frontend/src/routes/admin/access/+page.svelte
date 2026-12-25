<script lang="ts">
	import InviteNewUsers from '#lib/admin/InviteNewUsers.svelte';
	import Section from '#lib/admin/Section.svelte';
	import Invitations from '#lib/invitations/Invitations.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import PasswordLogin from '#lib/sso/PasswordLogin.svelte';

	let { data } = $props();
</script>

<Section title={m.admin_group_access()}>
	<Invitations returnTo="admin" showCreator />
	<InviteNewUsers />
	<PasswordLogin instance={data.instance} />
</Section>
