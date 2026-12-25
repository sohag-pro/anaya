import { Head } from '@inertiajs/react';
import { Link, Page, PageHeader, Section, Stack, Text } from '@anaya/ui';

interface Props {
  contactEmail: string | null;
}

export default function Privacy({ contactEmail }: Props) {
  return (
    <Page>
      <Head title="Privacy policy" />
      <PageHeader title="Privacy policy" subtitle="Effective 25 December 2026" />
      <Stack gap="lg">
        <Section title="What Anaya is">
          <Text as="p">
            Anaya is a private, self-hosted command center that one person runs on their own server. There is no
            sign-up, and nobody else has an account.
          </Text>
        </Section>
        <Section title="Google Drive access">
          <Text as="p">
            The Backups module can copy encrypted backup archives to the operator's Google Drive. It asks only for
            the drive.file permission, so it sees only the folder and the archives it creates. Each archive is
            encrypted with AES-256 and comes with a plain-text guide for restoring it.
          </Text>
        </Section>
        <Section title="How Google user data is used">
          <Text as="p">
            Drive access is used for backups and nothing else. The data is never shared, sold, used for
            advertising or used to train AI models. Anaya follows the Google API Services User Data Policy,
            including its Limited Use requirements.
          </Text>
        </Section>
        <Section title="Storage and security">
          <Text as="p">
            The Google refresh token is stored encrypted on the operator's server. Only the operator knows the
            archive passphrase. Signing in to Anaya needs a password and a second factor.
          </Text>
        </Section>
        <Section title="Retention and deletion">
          <Text as="p">
            Backups rotate through hourly, daily and monthly copies. The operator can revoke Anaya's access at any
            time from the third-party apps page of their Google Account. Archives already in Drive stay there until
            the operator deletes them.
          </Text>
        </Section>
        <Section title="Visitors">
          <Text as="p">
            Anaya has no analytics, advertising or tracking cookies. It sets a session cookie only when someone
            signs in.
          </Text>
        </Section>
        {contactEmail && (
          <Section title="Contact">
            <Text as="p">
              Questions about this policy go to <Link href={`mailto:${contactEmail}`}>{contactEmail}</Link>.
            </Text>
          </Section>
        )}
      </Stack>
    </Page>
  );
}
