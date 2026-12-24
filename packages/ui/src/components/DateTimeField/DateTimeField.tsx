import { useContext } from 'react';
import {
  Button as AriaButton,
  Calendar,
  CalendarCell,
  CalendarGrid,
  CalendarGridBody,
  CalendarGridHeader,
  CalendarHeaderCell,
  DateInput,
  DatePicker,
  DateSegment,
  Dialog,
  FieldError,
  Group,
  Heading,
  Label,
  Popover,
  Text as AriaText,
  type DatePickerProps,
  type DateValue,
} from 'react-aria-components';
import { Icon } from '../../icons/Icon';
import { useShellOptional } from '../AppShell/shell-context';
import { SheetPopoverContext } from '../Sheet/Sheet';
import { surfaceRoot } from '../Surface/surface-root';

export const dateTimeFieldOptions = {
  granularity: ['minute', 'day'],
} as const;

export type DateTimeFieldGranularity = (typeof dateTimeFieldOptions.granularity)[number];

export type DateTimeFieldProps<T extends DateValue = DateValue> = Omit<
  DatePickerProps<T>,
  'className' | 'style' | 'children' | 'granularity'
> & {
  /** The visible label above the field. */
  label: string;
  /** Help text between the label and the field. */
  description?: string;
  /** Marks the field invalid and shows this under it. It never blocks the next submit. */
  errorMessage?: string;
  /** `minute` edits the date and the time; `day` edits the date only. */
  granularity?: DateTimeFieldGranularity;
};

/**
 * A labelled date and time field: typed segments plus a button that opens a calendar in a thick glass popover.
 * Values are `@internationalized/date` objects; a `ZonedDateTime` keeps its time zone. Without `errorMessage`, the
 * error line shows the browser's own validation message or the message `Form` holds for this `name`.
 */
export function DateTimeField<T extends DateValue = DateValue>({
  label,
  description,
  errorMessage,
  granularity = 'minute',
  isInvalid,
  validationBehavior,
  ...rest
}: DateTimeFieldProps<T>) {
  const sheetHost = useContext(SheetPopoverContext);
  const shellHost = useShellOptional()?.overlayPopover;
  const portal = sheetHost ?? shellHost ?? undefined;
  return (
    <DatePicker<T>
      {...rest}
      granularity={granularity}
      isInvalid={isInvalid ?? (errorMessage ? true : undefined)}
      // As in TextField: a message the caller passes in (usually the server's) validates through ARIA, so it never
      // turns into a browser error that stops the next submit.
      validationBehavior={validationBehavior ?? (errorMessage ? 'aria' : undefined)}
      className="a-date-time-field"
    >
      <Label className="a-date-time-field-label">{label}</Label>
      {description ? (
        <AriaText slot="description" className="a-date-time-field-description">
          {description}
        </AriaText>
      ) : null}
      <Group className="a-date-time-field-group">
        <DateInput className="a-date-time-field-input">
          {(segment) => <DateSegment segment={segment} className="a-date-time-field-segment" />}
        </DateInput>
        <AriaButton className="a-date-time-field-button">
          <Icon name="calendar" />
        </AriaButton>
      </Group>
      <FieldError className="a-date-time-field-error">{errorMessage || undefined}</FieldError>
      <Popover
        {...surfaceRoot('thick', 'a-date-time-field-popover')}
        UNSTABLE_portalContainer={portal}
        placement="bottom start"
        offset={6}
      >
        <Dialog className="a-date-time-field-dialog">
          <Calendar className="a-date-time-field-calendar">
            <header className="a-date-time-field-calendar-header">
              <AriaButton slot="previous" className="a-date-time-field-calendar-nav">
                <Icon name="chevron-right" />
              </AriaButton>
              <Heading className="a-date-time-field-calendar-heading" />
              <AriaButton slot="next" className="a-date-time-field-calendar-nav">
                <Icon name="chevron-right" />
              </AriaButton>
            </header>
            <CalendarGrid className="a-date-time-field-calendar-grid">
              <CalendarGridHeader>
                {(day) => <CalendarHeaderCell className="a-date-time-field-calendar-weekday">{day}</CalendarHeaderCell>}
              </CalendarGridHeader>
              <CalendarGridBody>{(date) => <CalendarCell date={date} className="a-date-time-field-calendar-cell" />}</CalendarGridBody>
            </CalendarGrid>
          </Calendar>
        </Dialog>
      </Popover>
    </DatePicker>
  );
}

DateTimeField.options = dateTimeFieldOptions;
