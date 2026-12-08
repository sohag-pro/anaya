import { defineGallery } from '../gallery';
import { Row } from '../layout/Row';
import { Stack } from '../layout/Stack';
import { Icon } from './Icon';
import { iconNames } from './names';

export default [
  defineGallery({
    name: 'Icon',
    options: Icon.options,
    render: ({ size }) => <Icon name="missions" size={size} />,
    extras: [
      {
        label: 'All glyphs',
        render: () => (
          <Row gap="lg" wrap>
            {iconNames.map((name) => (
              <Stack key={name} gap="2xs" align="center">
                <Icon name={name} size="lg" />
                <span>{name}</span>
              </Stack>
            ))}
          </Row>
        ),
      },
    ],
  }),
];
